//! Las tarjetas que cuelgan de la música, los trabajos y Claude con el ratón encima. Se abren solas y, menos la de Claude, se
//! manejan: siguen abiertas mientras el ratón esté en el chip o en ellas.

use crate::animar::{Animar, Curva, Paso};
use crate::barra::Datos;
use crate::chips::{Camino, NARANJA, mascota};
use crate::color::con_alfa;
use crate::entrada::Entrada;
use crate::espectro::Espectro;
use crate::fotos::Fotos;
use crate::musica::{self, Musica};
use crate::plan::{self, CINCO, Limite, SEMANA};
use crate::reloj::{falta, ms};
use crate::tema::Tinta;
use crate::zona::{Letra, Peso, Zona, caja, letra};
use egui::{Align, Color32, Mesh, Pos2, Rect, Shape, pos2, vec2};
use serde_json::{Value, json};

/// Lo que aguanta abierta al salir el ratón.
const AGUANTA: f64 = 0.3;
/// Lo que se deja libre alrededor de las que se manejan: a los lados y abajo, y arriba.
const FUERA: f32 = 14.0;
const SOBRE: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cosa {
    Musica,
    Trabajos,
    Claude,
}

impl Cosa {
    fn dato(self) -> &'static str {
        match self {
            Self::Musica => "media",
            Self::Trabajos => "jobs",
            Self::Claude => "claude",
        }
    }
    /// Lo que tarda en salir y en irse.
    fn tarda(self) -> [f32; 2] {
        match self {
            Self::Musica => [0.34, 0.2],
            Self::Trabajos => [0.3, 0.18],
            Self::Claude => [0.15, 0.09],
        }
    }
    /// Lo que baja al salir.
    fn baja(self) -> f32 {
        match self {
            Self::Musica => 22.0,
            Self::Trabajos => 16.0,
            Self::Claude => 0.0,
        }
    }
    fn se_maneja(self) -> bool {
        self != Self::Claude
    }
}

/// Un chip con tarjeta que tiene el ratón encima.
pub struct Cuelga {
    pub cosa: Cosa,
    pub monitor: String,
    pub centro: f32,
    pub bajo: f32,
    /// Cuándo toca verla.
    pub sale: f64,
}

pub struct Puesta {
    pub cosa: Cosa,
    pub monitor: String,
    centro: f32,
    bajo: f32,
    /// Lo que mide la ventana.
    mide: [f32; 2],
    sale: Paso,
    fuera: bool,
    /// Cuándo salió: sus partes entran una tras otra.
    desde: f64,
    cierra: Option<f64>,
    anim: Animar,
    /// Tiene el ratón encima, o algo suyo agarrado.
    sobre: bool,
}

impl Puesta {
    /// `[x, y, ancho, alto]` en un monitor de ese ancho.
    pub fn sitio(&self, monitor: f32, margen: f32) -> [i32; 4] {
        let [ancho, alto] = self.mide;
        // La de la música va en la esquina, a la altura del borde de la barra; las demás, bajo su chip.
        let x = match self.cosa {
            Cosa::Musica => margen - FUERA,
            _ => (self.centro - ancho / 2.0).min(monitor - margen - ancho).max(margen),
        };
        [x, self.bajo, ancho, alto].map(|n| n.round() as i32)
    }

    /// Por dónde se entera del ratón, en su ventana. Llega hasta el chip, para poder pasar de él a ella.
    pub fn atiende(&self) -> [i32; 4] {
        if !self.cosa.se_maneja() {
            return [0; 4];
        }
        let [ancho, alto] = self.mide;
        [FUERA, 0.0, ancho - 2.0 * FUERA, alto - FUERA].map(|n| n as i32)
    }

    fn contiene(&self, p: Pos2) -> bool {
        let [x, y, a, b] = self.atiende().map(|n| n as f32);
        caja(x, y, a, b).contains(p)
    }
}

/// Lo que hace falta para pintarlas.
pub struct Con<'a> {
    pub z: &'a Zona,
    pub t: &'a Tinta,
    pub e: &'a Entrada,
    pub d: &'a Datos,
    pub fotos: &'a Fotos,
    pub espectro: &'a Espectro,
    pub ahora: f64,
}

pub struct Pintada {
    pub espera: Option<f64>,
    pub encima: bool,
}

#[derive(Default)]
pub struct Tarjetas {
    pub puestas: Vec<Puesta>,
    musica: Musica,
    /// Lo que se ha apuntado del límite de la semana; se lee al abrir la de Claude.
    historia: Vec<[f64; 2]>,
    /// Cuándo sale la que aún no ha salido.
    saldra: f64,
    /// Lo que hay que decirle a Quickshell.
    pide: Vec<Value>,
}

impl Tarjetas {
    pub fn pedidos(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.pide)
    }

    pub fn abierta(&self) -> bool {
        self.puestas.iter().any(|p| !p.fuera)
    }

    /// Abre la del chip y cierra las demás. `estorba`: cuelga otra cosa de la barra. Devuelve si cambia alguna ventana.
    pub fn tic(&mut self, chip: Option<Cuelga>, estorba: bool, d: &Datos, ahora: f64) -> bool {
        let chip = chip.filter(|c| d.hay(c.cosa.dato()) && c.sale.is_finite());
        let mut cambia = false;
        self.saldra = f64::INFINITY;
        for p in &mut self.puestas {
            let suyo = chip.as_ref().is_some_and(|c| c.cosa == p.cosa && c.monitor == p.monitor);
            let deja = suyo || (p.sobre && p.cosa.se_maneja() && d.hay(p.cosa.dato()));
            let [entra, sale] = p.cosa.tarda();
            if deja {
                p.cierra = None;
                if std::mem::take(&mut p.fuera) {
                    p.sale.ir(1.0, ahora, entra, Curva::Pronto);
                    cambia = true;
                }
            } else if !p.fuera {
                let ya = estorba || chip.is_some() || !p.cosa.se_maneja();
                let cuando = if ya { ahora } else { *p.cierra.get_or_insert(ahora + AGUANTA) };
                if ahora >= cuando {
                    (p.fuera, p.cierra) = (true, None);
                    p.sale.ir(0.0, ahora, sale, if p.cosa.se_maneja() { Curva::Entrar } else { Curva::Salir });
                    cambia = true;
                }
            }
            let mide = medir(p.cosa, d);
            cambia |= p.mide != mide;
            p.mide = mide;
        }
        let antes = self.puestas.len();
        self.puestas.retain(|p| !p.fuera || p.sale.sigue(ahora));
        cambia |= antes != self.puestas.len();
        if let Some(c) = chip.filter(|c| !self.puestas.iter().any(|p| p.cosa == c.cosa && p.monitor == c.monitor)) {
            if ahora < c.sale {
                self.saldra = c.sale;
                return cambia;
            }
            match c.cosa {
                Cosa::Musica => self.musica = Musica::default(),
                Cosa::Claude => self.historia = plan::historia(),
                Cosa::Trabajos => {}
            }
            let curva = if c.cosa.se_maneja() { Curva::Pronto } else { Curva::Salir };
            let mut sale = Paso::fijo(0.0);
            sale.ir(1.0, ahora, c.cosa.tarda()[0], curva);
            self.puestas.push(Puesta {
                mide: medir(c.cosa, d),
                cosa: c.cosa,
                monitor: c.monitor,
                centro: c.centro,
                bajo: c.bajo,
                sale,
                fuera: false,
                desde: ahora,
                cierra: None,
                anim: Animar::default(),
                sobre: false,
            });
            cambia = true;
        }
        cambia
    }

    /// Ya no están esos monitores.
    pub fn solo(&mut self, monitores: &[String]) {
        self.puestas.retain(|p| monitores.contains(&p.monitor));
    }

    pub fn proximo(&self) -> f64 {
        let de = |p: &Puesta| if p.fuera { p.sale.fin() } else { p.cierra.unwrap_or(f64::INFINITY) };
        self.puestas.iter().map(de).fold(self.saldra, f64::min)
    }

    fn con(&self, cosa: Cosa) -> bool {
        self.puestas.iter().any(|p| p.cosa == cosa)
    }

    /// Hace falta saber lo que suena.
    pub fn oye(&self, d: &Datos) -> bool {
        self.con(Cosa::Musica) && d.hay("media") && d.si("media", "playing")
    }

    /// La carátula que se ve en grande.
    pub fn foto<'a>(&self, d: &'a Datos) -> Option<&'a str> {
        Some(d.texto("media", "art")).filter(|a| self.con(Cosa::Musica) && !a.is_empty())
    }

    pub fn estado(&self) -> Value {
        let de = |p: &Puesta| json!([format!("{:?}", p.cosa), p.monitor, !p.fuera]);
        self.puestas.iter().map(de).collect()
    }

    pub fn pintar(&mut self, cosa: Cosa, monitor: &str, c: &Con) -> Pintada {
        let nada = Pintada { espera: None, encima: false };
        let Some(p) = self.puestas.iter_mut().find(|p| p.cosa == cosa && p.monitor == monitor) else { return nada };
        p.anim.empezar(c.ahora);
        let va = p.sale.en(c.ahora);
        let z = c.z.opaca(va).movida(vec2(0.0, (va - 1.0) * cosa.baja()));
        let c = &Con { z: &z, ..*c };
        let mut pinta =
            Pinta { c, an: &mut p.anim, monitor, pide: &mut self.pide, encima: false, espera: f64::INFINITY };
        let [ancho, alto] = p.mide;
        let r = caja(FUERA, SOBRE, ancho - 2.0 * FUERA, alto - SOBRE - FUERA);
        let agarra = match cosa {
            Cosa::Musica => {
                self.musica.pintar(&mut pinta, r, (c.ahora - p.desde) as f32 * 1000.0);
                self.musica.agarra()
            }
            Cosa::Trabajos => {
                trabajos(&mut pinta, r);
                false
            }
            Cosa::Claude => {
                claude(&mut pinta, caja(0.0, HUECO, ancho, alto - HUECO), &self.historia);
                false
            }
        };
        let (encima, espera) = (pinta.encima, pinta.espera);
        p.sobre = agarra || c.e.raton.is_some_and(|m| p.contiene(m));
        let sigue = p.anim.sigue || p.sale.sigue(c.ahora);
        Pintada { espera: Some(if sigue { c.ahora } else { espera }).filter(|e| e.is_finite()), encima }
    }
}

/// Lo que se usa al pintar una.
pub struct Pinta<'a> {
    pub c: &'a Con<'a>,
    pub an: &'a mut Animar,
    monitor: &'a str,
    pide: &'a mut Vec<Value>,
    pub encima: bool,
    espera: f64,
}

impl Pinta<'_> {
    pub fn no_mas_tarde(&mut self, cuando: f64) {
        self.espera = self.espera.min(cuando);
    }

    /// El ratón está ahí, y es algo que se pulsa.
    pub fn sobre(&mut self, r: Rect) -> bool {
        let si = self.c.e.raton.is_some_and(|m| r.contains(m));
        self.encima |= si;
        si
    }

    /// Se ha apretado y soltado ahí.
    pub fn pulsado(&self, r: Rect) -> bool {
        self.c.e.sueltas.iter().any(|(a, b)| r.contains(*a) && r.contains(*b))
    }

    pub fn apretado(&self, r: Rect) -> bool {
        self.c.e.abajo.is_some_and(|p| r.contains(p)) && self.c.e.raton.is_some_and(|p| r.contains(p))
    }

    pub fn decir(&mut self, mut que: Value) {
        que["bar"] = self.monitor.into();
        self.pide.push(que);
    }
}

fn medir(cosa: Cosa, d: &Datos) -> [f32; 2] {
    let con = |[a, b]: [f32; 2]| [a + 2.0 * FUERA, b + SOBRE + FUERA];
    match cosa {
        Cosa::Musica => con(musica::MIDE),
        Cosa::Trabajos => {
            let n = d.de("jobs").as_array().map_or(0, Vec::len).max(1) as f32;
            con([340.0, n * (FILA + 2.0) - 2.0 + 20.0])
        }
        Cosa::Claude => [312.0, Plan::de(d).alto() + 2.0 * MARGEN + HUECO],
    }
}

// ---- los trabajos

const FILA: f32 = 48.0;

/// Si no cabe, se quita de en medio: el final de un archivo dice qué es.
fn acortar(z: &Zona, s: &str, l: Letra, ancho: f32) -> String {
    if z.mide(s, l) <= ancho {
        return s.to_owned();
    }
    let v: Vec<char> = s.chars().collect();
    let con = |n: usize| {
        let (a, b) = (n.div_ceil(2), n / 2);
        v[..a].iter().chain(['…'].iter()).chain(&v[v.len() - b..]).collect::<String>()
    };
    let (mut si, mut no) = (0, v.len());
    while no - si > 1 {
        let n = (si + no) / 2;
        if z.mide(&con(n), l) <= ancho { si = n } else { no = n }
    }
    con(si)
}

/// Los botones de cada uno, y lo que hacen.
fn botones(u: &Value) -> Vec<(char, Value)> {
    let clase = u["kind"].as_str().unwrap_or("");
    let hace = |que: &str| json!({"do": que, "kind": clase});
    match clase {
        "recorder" => vec![('\u{f04db}', hace("job"))],
        "timer" => {
            let mut v = Vec::new();
            if u["first"] == true {
                v.push((if u["paused"] == true { '\u{f040a}' } else { '\u{f03e4}' }, hace("job")));
            }
            v.push(('\u{f0156}', json!({"do": "jobDrop", "kind": clase, "key": u["key"]})));
            v
        }
        "download" => vec![('\u{f0770}', hace("job"))],
        "power" => vec![('\u{f0156}', hace("jobCancel"))],
        "updates" => vec![('\u{f018d}', hace("job"))],
        _ => Vec::new(),
    }
}

fn trabajos(p: &mut Pinta, r: Rect) {
    let c = p.c;
    let (z, t) = (c.z, c.t);
    z.superficie(r, 14.0, t.flotante(), t.filo());
    let todos = c.d.de("jobs").as_array().map_or(&[][..], Vec::as_slice);
    for (i, u) in todos.iter().enumerate() {
        let s = |k: &str| u[k].as_str().unwrap_or("");
        let y = r.top() + 10.0 + i as f32 * (FILA + 2.0);
        let (x, fin) = (r.left() + 10.0, r.right() - 12.0);
        let graba = s("kind") == "recorder";
        let tono = if graba { t.error } else { t.acento };
        let centro = pos2(x + 21.0, y + FILA / 2.0);
        z.aro(centro, 17.0, 3.0, if graba { con_alfa(tono, 0.35) } else { t.linea() });
        let parte = u["frac"].as_f64().unwrap_or(-1.0).clamp(0.0, 1.0) as f32;
        let parte = p.an.hacia(("anillo", s("kind"), s("key")), parte, 0.3, Curva::Salir);
        z.arco(centro, 15.5, 3.0, parte, tono);
        if graba {
            z.circulo(centro, 6.0, tono);
        } else if let Some(g) = s("glyph").chars().next() {
            z.icono(Rect::from_center_size(centro, vec2(16.0, 16.0)), g, 16.0, t.texto);
        }
        let suyos = botones(u);
        let mut en = fin - (suyos.len() as f32 * 34.0 - 4.0).max(0.0);
        let ancho = en - 8.0 - (x + 50.0);
        let l = letra(13.0, t.texto).fuerte();
        z.texto(caja(x + 50.0, y + 6.0, ancho + 1.0, 19.0), Align::Min, &acortar(z, s("title"), l, ancho), l);
        let detalle = format!("{}{}", s("detail"), if u["paused"] == true { "  ·  en pausa" } else { "" });
        z.cifras(caja(x + 50.0, y + 25.0, ancho, 17.0), Align::Min, &detalle, letra(11.0, t.tenue));
        for (n, (g, que)) in suyos.into_iter().enumerate() {
            let b = caja(en, y + 9.0, 30.0, 30.0);
            let sobre = p.sobre(b);
            let caliente = p.an.si(("boton", s("key"), n), sobre, 0.16);
            z.rect(b, 15.0, crate::color::entre(t.sutil(), t.encima(), caliente));
            z.icono(b, g, 15.0, t.texto);
            if p.pulsado(b) {
                p.decir(que);
            }
            en += 34.0;
        }
    }
}

// ---- Claude

const MARGEN: f32 = 14.0;
/// Lo que queda libre entre la barra y la de Claude.
const HUECO: f32 = 6.0;
const ENTRE: f32 = 10.0;

/// Lo que dice la de Claude.
struct Plan {
    ahora: f64,
    cinco: Option<Limite>,
    semana: Option<Limite>,
    pronostico: Option<String>,
    sesiones: Vec<String>,
}

impl Plan {
    fn de(d: &Datos) -> Self {
        let v = d.de("claude");
        let ahora = ms() / 1000.0;
        let semana = Limite::leer(&v["week"], SEMANA, ahora);
        let sesiones = v["sessions"].as_array().into_iter().flatten().map(|s| {
            let como = match s["state"].as_str() {
                Some("busy") => "Trabajando",
                Some("waiting") => "Te espera",
                Some("done") => "Terminó",
                _ => "Sin nada que hacer",
            };
            format!("{como}  ·  {}", s["name"].as_str().unwrap_or(""))
        });
        Self {
            ahora,
            cinco: Limite::leer(&v["five"], CINCO, ahora),
            semana,
            pronostico: semana.and_then(|s| s.pronostico(ahora)),
            sesiones: sesiones.collect(),
        }
    }

    fn alto(&self) -> f32 {
        let mut y = 22.0;
        if self.cinco.is_some() {
            y += ENTRE + 82.0;
        }
        if self.semana.is_some() {
            y += ENTRE + if self.cinco.is_some() { 60.0 } else { 82.0 };
            y += ENTRE + SEMANAL + if self.pronostico.is_some() { 24.0 } else { 0.0 };
        }
        if self.cinco.is_some() || self.semana.is_some() {
            y += ENTRE + 1.0;
        }
        y + ENTRE + 19.0 * self.sesiones.len() as f32 + 18.0
    }

    /// Si se gasta más deprisa de lo que pasa el tiempo.
    fn cabeza(&self) -> &'static str {
        let Some(l) = self.cinco else { return "Claude Code" };
        match l.usado / 100.0 - l.pasado(self.ahora) {
            _ if l.usado >= 100.0 => "Límite alcanzado",
            n if n > 0.1 => "Más rápido que el reloj",
            n if n < -0.1 => "Vas con margen",
            _ => "Vas al ritmo del reloj",
        }
    }
}

fn claude(p: &mut Pinta, r: Rect, historia: &[[f64; 2]]) {
    let c = p.c;
    let (z, t) = (c.z, c.t);
    let plan = Plan::de(c.d);
    let como = c.d.texto("claude", "state");
    p.no_mas_tarde(c.ahora + falta(60.0));
    z.superficie(r, 12.0, t.flotante(), t.filo());
    let (x, ancho) = (r.left() + MARGEN, r.width() - 2.0 * MARGEN);
    let mut y = r.top() + MARGEN;
    z.texto(caja(x, y, ancho, 22.0), Align::Min, plan.cabeza(), letra(15.0, t.texto).de(Peso::Grueso));
    y += 22.0;
    let tono = |l: &Limite, normal: Color32| match l.usado {
        n if n >= 95.0 => t.error,
        n if n >= 80.0 => t.ojo(),
        _ => normal,
    };
    let limites = [("5 horas", plan.cinco, NARANJA), ("Semana", plan.semana, t.acento)];
    for (i, (nombre, l, normal)) in limites.into_iter().enumerate() {
        let Some(l) = l else { continue };
        y += ENTRE;
        let anda = i == 0 || plan.cinco.is_none();
        let alto = if anda { 40.0 } else { 18.0 };
        let pasado = l.pasado(plan.ahora);
        let camino = Camino { r: caja(x, y, ancho, alto), px: 4.0, anda, reloj: Some(pasado as f32) };
        let va = p.an.hacia(("gastado", i), l.usado as f32 / 100.0, 0.6, Curva::Salir);
        camino.pintar(z, t, va, tono(&l, normal));
        if anda {
            let mut paso = 0;
            if como == "busy" {
                paso = (c.ahora / 0.32) as u64;
                p.no_mas_tarde((paso + 1) as f64 * 0.32);
            }
            let despierto = p.an.hacia("despierto", if como == "idle" { 0.55 } else { 1.0 }, 0.18, Curva::Salir);
            mascota(&z.opaca(despierto), [camino.en(va) - 24.0, camino.suelo() - 28.0], 4.0, como, paso);
        }
        y += alto + 2.0;
        let (l12, l11, fin) = (letra(12.0, t.texto), letra(11.0, t.tenue), caja(x, y, ancho, 20.0));
        z.texto(fin, Align::Min, nombre, l12);
        let en = x + z.mide(&format!("{nombre}  "), l12);
        z.cifras(caja(en, y, ancho, 20.0), Align::Min, &format!("{:.0} %", l.usado), l12.de(Peso::Grueso));
        z.cifras(fin, Align::Max, &format!("ha pasado el {:.0} % del tiempo", pasado * 100.0), l11);
        y += 22.0;
        let fin = caja(x, y, ancho, 18.0);
        z.cifras(fin, Align::Min, &format!("Se renueva {}", l.cuando(plan.ahora)), letra(11.0, t.texto));
        z.cifras(fin, Align::Max, &format!("en {}", l.falta(plan.ahora)), l11);
        y += 18.0;
    }
    if let Some(l) = plan.semana {
        y += ENTRE;
        semana(z, t, caja(x, y, ancho, SEMANAL), &l, (historia, plan.ahora), tono(&l, t.acento));
        y += SEMANAL;
        if let Some(s) = &plan.pronostico {
            z.cifras(caja(x, y + 6.0, ancho, 18.0), Align::Min, s, letra(11.0, t.texto));
            y += 24.0;
        }
    }
    if plan.cinco.is_some() || plan.semana.is_some() {
        y += ENTRE;
        z.rect(caja(x, y, ancho, 1.0), 0.0, t.linea());
        y += 1.0;
    }
    y += ENTRE;
    for s in &plan.sesiones {
        z.texto(caja(x, y, ancho, 19.0), Align::Min, s, letra(13.0, t.texto));
        y += 19.0;
    }
    z.texto(caja(x, y, ancho, 18.0), Align::Min, "Clic: ir a su terminal", letra(11.0, t.tenue));
}

const SEMANAL: f32 = 74.0;

/// Cómo ha ido la semana: lo gastado, el paso parejo en una línea de trazos, y los días debajo.
fn semana(z: &Zona, t: &Tinta, r: Rect, l: &Limite, (historia, ahora): (&[[f64; 2]], f64), tono: Color32) {
    let suelo = r.bottom() - 18.0;
    let en = |[x, y]: [f32; 2]| pos2(r.left() + x * r.width(), suelo - y.min(1.0) * (suelo - r.top() - 5.0));
    for ([a, b], s) in l.dias() {
        let (a, b) = (r.left() + a * r.width(), r.left() + b * r.width());
        if a > r.left() + 1.0 {
            z.rect(caja(a, r.top(), 1.0, suelo - r.top()), 0.0, con_alfa(t.texto, 0.08));
        }
        z.texto(caja(a, suelo + 2.0, b - a, 16.0), Align::Center, s, letra(11.0, t.tenue));
    }
    z.rect(caja(r.left(), suelo, r.width(), 1.0), 0.0, con_alfa(t.texto, 0.2));
    let (a, b) = (en([0.0, 0.0]), en([1.0, 1.0]));
    let (largo, hacia) = ((b - a).length(), (b - a).normalized());
    let mut va = 0.0;
    while va < largo {
        z.trazo(&[a + hacia * va, a + hacia * (va + 6.0).min(largo)], 1.5, con_alfa(t.texto, 0.32));
        va += 10.5;
    }
    let v: Vec<Pos2> = l.curva(historia, ahora).into_iter().map(en).collect();
    let mut m = Mesh::default();
    for (i, p) in v.iter().enumerate() {
        m.colored_vertex(*p, con_alfa(tono, 0.14));
        m.colored_vertex(pos2(p.x, suelo), con_alfa(tono, 0.14));
        if i > 0 {
            let k = 2 * i as u32;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k, k - 1, k + 1);
        }
    }
    z.poner(Shape::mesh(m));
    // Dos puntos en el mismo sitio no dicen hacia dónde va la línea.
    let mut linea = v.clone();
    linea.dedup_by(|a, b| (*a - *b).length() < 0.05);
    z.trazo(&linea, 2.0, tono);
    if let Some(p) = v.last() {
        z.circulo(*p, 5.0, t.panel);
        z.circulo(*p, 3.0, tono);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn datos() -> Datos {
        let mut b = crate::barra::Barra::default();
        b.sabe("media", &json!({"text": "x"}), 0.0);
        b.sabe("jobs", &json!([{"kind": "timer"}, {"kind": "power"}]), 0.0);
        b.sabe("claude", &json!({}), 0.0);
        b.datos
    }

    fn chip(cosa: Cosa, sale: f64) -> Option<Cuelga> {
        Some(Cuelga { cosa, monitor: "A".into(), centro: 100.0, bajo: 37.0, sale })
    }

    #[test]
    fn espera_a_salir_y_aguanta_al_irse() {
        let (mut v, d) = (Tarjetas::default(), datos());
        assert!(!v.tic(chip(Cosa::Musica, 1.35), false, &d, 1.0) && v.proximo() == 1.35);
        assert!(v.tic(chip(Cosa::Musica, 1.35), false, &d, 1.35) && v.abierta());
        // Fuera del chip aguanta un poco, y si el ratón llega a ella se queda.
        assert!(!v.tic(None, false, &d, 2.0) && v.proximo() == 2.3);
        v.puestas[0].sobre = true;
        assert!(!v.tic(None, false, &d, 2.4) && v.abierta());
        v.puestas[0].sobre = false;
        v.tic(None, false, &d, 3.0);
        assert!(v.tic(None, false, &d, 3.31) && !v.abierta() && v.puestas.len() == 1);
        // A medio irse, vuelve.
        assert!(v.tic(chip(Cosa::Musica, 1.35), false, &d, 3.4) && v.abierta());
        v.tic(None, true, &d, 4.0); // otra cosa cuelga de la barra: no aguanta
        assert!(!v.abierta() && v.tic(None, false, &d, 4.5) && v.puestas.is_empty());
    }

    #[test]
    fn la_de_otro_chip_la_releva() {
        let (mut v, d) = (Tarjetas::default(), datos());
        v.tic(chip(Cosa::Trabajos, 1.0), false, &d, 1.0);
        v.tic(chip(Cosa::Claude, 1.5), false, &d, 1.5);
        let como: Vec<_> = v.puestas.iter().map(|p| (p.cosa, p.fuera)).collect();
        assert_eq!(como, [(Cosa::Trabajos, true), (Cosa::Claude, false)]);
        v.tic(chip(Cosa::Claude, f64::INFINITY), false, &d, 2.0); // se ha pulsado
        assert!(!v.abierta());
    }

    #[test]
    fn miden_lo_que_llevan() {
        let d = datos();
        assert_eq!(medir(Cosa::Trabajos, &d), [368.0, 140.0]);
        assert_eq!(medir(Cosa::Claude, &d), [312.0, 50.0 + 28.0 + 6.0]);
        assert_eq!(medir(Cosa::Musica, &Datos::default()), [508.0, 160.0]);
    }

    #[test]
    fn cada_trabajo_tiene_sus_botones() {
        let n = |v: Value| botones(&v).len();
        assert_eq!(n(json!({"kind": "timer", "first": true})), 2);
        assert_eq!((n(json!({"kind": "timer"})), n(json!({"kind": "recorder"})), n(json!({}))), (1, 1, 0));
        assert_eq!(botones(&json!({"kind": "timer", "key": "t7"}))[0].1["key"], "t7");
    }
}
