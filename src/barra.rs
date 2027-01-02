//! La barra de arriba: qué se sabe de cada cosa, qué se hace al pulsarla y cómo se reparte. Los chips están en `chips.rs`.
//!
//! La hora, los espacios y los accesos directos los lleva ella; lo demás se lo dice `saber.rs`. De Quickshell solo llega lo
//! de sus paneles: `{"bar": {"panel": {…}}}`. Un `null` es que ya no lo hay.

use crate::animar::{Animar, Curva};
use crate::chips::{self, Lugar, Pieza};
use crate::entrada::Entrada;
use crate::entradas::Entradas;
use crate::escritorio::{Escritorio, Ventana};
use crate::espacios::Espacios;
use crate::espectro::Espectro;
use crate::fotos::Fotos;
use crate::globo::{Dibujo, Fila, Globo, Previa};
use crate::hypr;
use crate::reloj::{self, Reloj};
use crate::tarjeta::{Cosa, Cuelga};
use crate::tema::Tinta;
use crate::zona::{Zona, caja};
use egui::epaint::RectShape;
use egui::{Color32, CornerRadius, Rect, pos2, vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::process::Command;

pub const ALTO: f32 = 33.0;
const REDONDEO: f32 = 10.0;
/// Entre los chips de la derecha y los bordes de la barra.
const DENTRO: f32 = 4.0;
/// Lo que se espera con el ratón encima para enseñar el globo; si acaba de verse otro, nada.
const RETARDO: f64 = 0.35;
const SEGUIDO: f64 = 0.6;
/// Lo que se ve un mensaje en un chip.
const DICHO: f64 = 2.6;
/// Al empezar no se cuenta como cambio lo que solo se está leyendo.
const CALLADA: f64 = 2.5;
/// Lo que se espera a Quickshell antes de poner la barra sin él, y antes de olvidar lo que dijo si se va.
const SIN_EL: f64 = 0.2;
const OLVIDO: f64 = 4.0;

/// Cada cosa que se puede pulsar o señalar.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Quien {
    Reloj,
    Musica,
    App(usize),
    Espacio(i64),
    Especial,
    Trabajo(String),
    Claude,
    Bateria,
    Micro,
    Campana,
    Volumen,
    Red,
    Procesador,
    Grafica,
    Memoria,
    Novedades,
    Mayusculas,
    Bandeja,
}

/// Lo que se dice un momento al lado de un icono.
#[derive(Clone, Default)]
pub struct Dicho {
    pub texto: String,
    pub icono: Option<String>,
    pub claude: bool,
    pub hasta: f64,
}

/// El volumen acaba de cambiar.
#[derive(Clone, Copy)]
pub struct Golpe {
    pub desde: f64,
    /// Cuánto brillaba ya.
    pub habia: f32,
    pub sube: bool,
}

impl Golpe {
    /// De 0 a 1: se enciende deprisa y se apaga despacio.
    pub fn en(&self, ahora: f64) -> f32 {
        let t = (ahora - self.desde) as f32;
        let onda = |x: f32| (1.0 - (std::f32::consts::PI * x.clamp(0.0, 1.0)).cos()) / 2.0;
        if t < 0.16 { self.habia + (1.0 - self.habia) * onda(t / 0.16) } else { 1.0 - onda((t - 0.16) / 0.7) }
    }
}

/// Lo que se sabe, igual para todos los monitores.
#[derive(Default)]
pub struct Datos {
    /// Lo último que se dijo de cada cosa. Lo que ya no está se guarda para que se vea mientras se recoge.
    cosas: HashMap<String, Value>,
    hay: HashMap<String, bool>,
    /// Los trabajos en marcha, por clase, y si siguen.
    pub trabajos: HashMap<String, (Vec<Value>, bool)>,
    pub dichos: HashMap<Quien, Dicho>,
    pub golpe: Option<Golpe>,
    pub escritorio: Escritorio,
    pub entradas: Entradas,
    /// Los iconos de los juegos, que se buscan aparte. `None`: se está buscando.
    juegos: HashMap<String, Option<String>>,
    pub reloj: Reloj,
    pub ajustes: Value,
    /// Cuándo se supo algo por primera vez.
    desde: Option<f64>,
    /// El panel que hay abierto de los de esta shell: el monitor y cuál.
    pub mio: Option<(String, &'static str)>,
    /// Quickshell está conectado.
    con_el: bool,
}

/// Lo que cuenta Quickshell: cuál de sus paneles está abierto en cada monitor, y lo próximo del calendario.
const DE_EL: [&str; 2] = ["panel", "next"];

static NADA: Value = Value::Null;

impl Datos {
    pub fn de(&self, que: &str) -> &Value {
        self.cosas.get(que).unwrap_or(&NADA)
    }
    pub fn hay(&self, que: &str) -> bool {
        self.hay.get(que) == Some(&true)
    }
    pub fn numero(&self, que: &str, cual: &str) -> f32 {
        self.de(que)[cual].as_f64().unwrap_or(0.0) as f32
    }
    pub fn si(&self, que: &str, cual: &str) -> bool {
        self.de(que)[cual] == true
    }
    pub fn texto(&self, que: &str, cual: &str) -> &str {
        self.de(que)[cual].as_str().unwrap_or("")
    }
    /// El panel que hay abierto en ese monitor, de esta shell o de Quickshell.
    pub fn panel(&self, monitor: &str) -> &str {
        match &self.mio {
            Some((m, p)) if m == monitor => p,
            _ => self.texto("panel", monitor),
        }
    }
    /// Los chips van juntos en un panel, con una línea entre cada dos.
    pub fn juntos(&self) -> bool {
        self.ajustes["bar"]["groupChips"] != false
    }
    pub fn islas(&self) -> bool {
        self.ajustes["bar"]["style"] == "islands"
    }
    fn flota(&self) -> bool {
        self.ajustes["bar"]["style"] == "float"
    }
    pub fn onda(&self) -> bool {
        self.ajustes["media"]["barWave"] != false
    }

    pub fn zona(&self, monitor: &str, cual: &str) -> Vec<String> {
        let reparto = &self.ajustes["bar"]["layout"];
        let suyo = [&reparto[monitor], &reparto["default"]].into_iter().find(|r| r.is_object());
        if let Some(r) = suyo {
            let v = r[cual].as_array().cloned().unwrap_or_default();
            return v.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect();
        }
        let de_siempre: &[&str] = match cual {
            "left" => &["clock", "media"],
            "center" => &["dock", "workspaces"],
            _ => &[
                "jobs",
                "claude",
                "caps",
                "battery",
                "mic",
                "notifications",
                "volume",
                "network",
                "cpu",
                "gpu",
                "memory",
                "updates",
                "tray",
            ],
        };
        de_siempre.iter().map(|s| (*s).to_owned()).collect()
    }

    /// Los accesos directos: la entrada, el nombre y los trozos de clase de sus ventanas.
    pub fn accesos(&self) -> Vec<(String, String, Vec<String>)> {
        // Sin ajustes no hay ninguno: se fijan desde el lanzador.
        let Some(v) = self.ajustes["bar"]["dock"].as_array() else { return Vec::new() };
        let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
        let clases = |v: &Value| v.as_array().into_iter().flatten().map(|c| s(c).to_lowercase()).collect();
        v.iter().map(|a| (s(&a["id"]), s(&a["name"]), clases(&a["classes"]))).collect()
    }

    /// Las ventanas abiertas de un acceso directo.
    pub fn suyas(&self, clases: &[String]) -> Vec<&Ventana> {
        let es = |v: &&Ventana| {
            let clase = v.clase.to_lowercase();
            clases.iter().any(|c| !c.is_empty() && clase.contains(c.as_str()))
        };
        self.escritorio.ventanas.iter().filter(es).collect()
    }

    pub fn dibujo(&self, v: &Ventana) -> Dibujo {
        let clase = v.clase.to_lowercase();
        if clase.starts_with("steam_app_") {
            return match self.juegos.get(&juego(&clase, v.pid)) {
                Some(Some(foto)) if !foto.is_empty() => Dibujo::Foto(foto.clone()),
                _ => Dibujo::Letra('\u{f02b4}'),
            };
        }
        if let Some(foto) = self.entradas.de_clase(&v.clase).filter(|_| !clase.is_empty()) {
            return Dibujo::Foto(foto);
        }
        const SUELTOS: [(&str, char); 8] = [
            ("kitty", '\u{f489}'),
            ("spotify", '\u{f04c7}'),
            ("chrome", '\u{f268}'),
            ("helium", '\u{f268}'),
            ("code", '\u{f0a1e}'),
            ("heroic", '\u{f02b4}'),
            ("steam", '\u{f04d3}'),
            ("mpv", '\u{f36e}'),
        ];
        Dibujo::Letra(SUELTOS.iter().find(|s| clase.contains(s.0)).map_or('\u{f0c8}', |s| s.1))
    }

    fn fila(&self, v: &Ventana) -> Fila {
        Fila { dibujo: Some(self.dibujo(v)), texto: v.titulo.clone() }
    }

    fn previa(&self, v: &Ventana) -> Previa {
        let [a, b] = v.mide;
        let aspecto = if a > 0.0 && b > 0.0 { (a / b).clamp(0.5, 2.4) } else { 1.6 };
        Previa { direccion: v.direccion, aspecto, fila: self.fila(v) }
    }

    fn di(&mut self, quien: Quien, texto: &str, ahora: f64) {
        let d = Dicho { texto: texto.into(), hasta: ahora + DICHO, ..Default::default() };
        self.dichos.insert(quien, d);
    }

    /// Una cosa ha cambiado.
    fn poner(&mut self, que: &str, v: &Value, ahora: f64) {
        let desde = *self.desde.get_or_insert(ahora);
        let antes = if self.hay(que) { self.de(que).clone() } else { Value::Null };
        if ahora > desde + CALLADA && !antes.is_null() && !v.is_null() {
            let cambia = |k: &str| antes[k] != v[k];
            match que {
                "volume" if cambia("name") => {}
                "volume" => {
                    if cambia("volume") || cambia("muted") {
                        let habia = self.golpe.map_or(0.0, |g| g.en(ahora));
                        let sube = v["volume"].as_f64() >= antes["volume"].as_f64();
                        self.golpe = Some(Golpe { desde: ahora, habia, sube });
                    }
                    if cambia("muted") {
                        self.di(Quien::Volumen, if v["muted"] == true { "Silenciado" } else { "Activado" }, ahora);
                    }
                }
                "mic" if cambia("muted") || cambia("used") => {
                    let texto = match () {
                        _ if v["muted"] == true => "Silenciado",
                        _ if v["used"] == true => "Usándose",
                        _ => "Activado",
                    };
                    self.di(Quien::Micro, texto, ahora);
                }
                "bell" if cambia("dnd") => {
                    self.di(Quien::Campana, if v["dnd"] == true { "No molestar" } else { "Notificaciones" }, ahora);
                }
                _ => {}
            }
        }
        if que == "jobs" {
            self.trabajos.values_mut().for_each(|t| t.1 = false);
            let mut nuevos: HashMap<String, Vec<Value>> = HashMap::new();
            for t in v.as_array().into_iter().flatten() {
                nuevos.entry(t["kind"].as_str().unwrap_or("").to_owned()).or_default().push(t.clone());
            }
            self.trabajos.extend(nuevos.into_iter().map(|(k, v)| (k, (v, true))));
        }
        self.hay.insert(que.to_owned(), !v.is_null() && *v != false);
        if !v.is_null() {
            self.cosas.insert(que.to_owned(), v.clone());
        }
    }

    fn olvidar(&mut self) {
        for k in DE_EL {
            self.hay.remove(k);
            self.cosas.remove(k);
        }
    }
}

/// Por qué se busca el icono de un juego: su número de Steam, y si no se sabe, su proceso.
fn juego(clase: &str, pid: i64) -> String {
    let numero = clase.trim_start_matches("steam_app_");
    if numero.chars().all(|c| c.is_ascii_digit()) { numero.into() } else { format!("pid:{pid}") }
}

/// Lo que hay que hacer fuera de aquí.
pub enum Pide {
    /// Decírselo a Quickshell.
    Decir(Value),
    /// A Hyprland: con los ajustes en Lua, y sin ellos.
    Hypr(String, String),
    /// Abrir o cerrar uno de los paneles de esta shell, en ese monitor.
    Panel(&'static str, String),
    NoMolestar,
    Lanzar(Box<Command>),
    /// Buscar el icono de un juego: para quién, y su número y su proceso.
    Juego(String, String, i64),
}

/// Lo de un monitor.
#[derive(Default)]
pub struct Vista {
    pub anim: Animar,
    pub espacios: Espacios,
    /// Dónde quedó cada cosa la última vez que se pintó.
    sitios: Vec<Lugar>,
    encima: Option<(Quien, f64)>,
    rueda: f32,
    /// Los accesos que se están abriendo, y desde cuándo.
    pub abriendo: HashMap<usize, f64>,
    /// Las imágenes que han hecho falta.
    pub fotos: Vec<String>,
    /// Cuándo hay que volver a pintar aunque no se mueva nada.
    pub espera: f64,
}

impl Vista {
    pub fn no_mas_tarde(&mut self, cuando: f64) {
        self.espera = self.espera.min(cuando);
    }
    pub fn encima(&self, q: &Quien) -> bool {
        self.encima.as_ref().is_some_and(|e| e.0 == *q)
    }
    pub fn color(&mut self, quien: &str, c: Color32, dura: f32) -> Color32 {
        self.anim.color(quien, c, dura)
    }
}

/// Lo que se usa para pintar.
pub struct C<'a> {
    pub z: &'a Zona,
    pub t: &'a Tinta,
    pub d: &'a Datos,
    pub fotos: &'a Fotos,
    pub espectro: &'a Espectro,
    pub monitor: &'a str,
    pub ahora: f64,
}

pub struct Pintada {
    pub espera: f64,
    pub encima: bool,
}

#[derive(Default)]
pub struct Barra {
    pub datos: Datos,
    vistas: HashMap<String, Vista>,
    pide: Vec<Pide>,
    globo: Option<Globo>,
    globo_visto: f64,
    /// Cuándo se fue Quickshell.
    ido: Option<f64>,
    /// La barra ya se puede poner.
    puesta: bool,
    /// Hay una tarjeta abierta debajo de un chip.
    con_tarjeta: bool,
}

impl Barra {
    pub fn nueva() -> Self {
        let mut b = Self::default();
        b.datos.entradas = Entradas::nuevas();
        b.datos.reloj = Reloj::nuevo();
        b.preguntar();
        b
    }

    pub fn puesta(&self) -> bool {
        self.puesta
    }

    /// Cuánto baja la barra de arriba y de los lados.
    pub fn margen(&self) -> i32 {
        if self.datos.flota() || self.datos.islas() { 4 } else { 0 }
    }

    /// Vuelve a preguntar a Hyprland cómo está todo.
    pub fn preguntar(&mut self) {
        let Some(todo) = hypr::todo() else { return };
        let d = &mut self.datos;
        d.escritorio.leer(&todo);
        // Una ventana de algo recién instalado: puede que aún no se sepa cuál es su icono.
        let nueva = |v: &Ventana| {
            !v.clase.is_empty() && !v.clase.starts_with("steam_app_") && d.entradas.de_clase(&v.clase).is_none()
        };
        if d.escritorio.ventanas.iter().any(nueva) && d.entradas.vieja() {
            d.entradas.releer();
        }
        for v in &d.escritorio.ventanas {
            let clase = v.clase.to_lowercase();
            if !clase.starts_with("steam_app_") {
                continue;
            }
            let cual = juego(&clase, v.pid);
            if let Entry::Vacant(sitio) = d.juegos.entry(cual) {
                let cual = sitio.key().clone();
                let numero = if cual.starts_with("pid:") { String::new() } else { cual.clone() };
                self.pide.push(Pide::Juego(cual, numero, v.pid));
                sitio.insert(None);
            }
        }
    }

    pub fn icono_de_juego(&mut self, cual: String, foto: String) {
        self.datos.juegos.insert(cual, Some(foto));
    }

    /// Lo que cuenta Quickshell. `false` si no habla de la barra.
    pub fn llega(&mut self, m: &Value, ahora: f64) -> bool {
        if let Some(cosas) = m["bar"].as_object() {
            let suyas = cosas.iter().filter(|c| DE_EL.contains(&c.0.as_str()));
            suyas.for_each(|(k, v)| self.datos.poner(k, v, ahora));
            return true;
        }
        false
    }

    /// Lo que se sabe aquí mismo. Devuelve si ha cambiado.
    pub fn sabe(&mut self, que: &str, v: &Value, ahora: f64) -> bool {
        // Lo que se fue sigue guardado: si vuelve igual también es un cambio.
        let cambia = match self.datos.hay.get(que) {
            Some(hay) if v.is_null() => *hay,
            Some(false) if *v != false => true,
            _ => self.datos.cosas.get(que) != Some(v),
        };
        if cambia {
            self.datos.poner(que, v, ahora);
        }
        cambia
    }

    /// Ha llegado una notificación.
    pub fn dice_la_campana(&mut self, texto: String, icono: Option<String>, claude: bool, ahora: f64) {
        // Con la lista abierta ya se está viendo.
        if self.datos.mio.as_ref().is_none_or(|p| p.1 != "notif") {
            let dicho = Dicho { texto, icono, claude, hasta: ahora + DICHO };
            self.datos.dichos.insert(Quien::Campana, dicho);
        }
    }

    /// Quickshell se ha conectado: la barra es de aquí.
    pub fn con_el(&mut self) {
        (self.datos.con_el, self.ido, self.puesta) = (true, None, true);
    }

    pub fn sin_el(&mut self, ahora: f64) {
        if std::mem::take(&mut self.datos.con_el) {
            self.ido = Some(ahora);
        }
    }

    pub fn oye(&self) -> bool {
        let d = &self.datos;
        self.puesta
            && d.onda()
            && d.hay("media")
            && d.si("media", "playing")
            && self.vistas.keys().any(|m| self.se_ve(m))
    }

    /// No la tapa algo a pantalla completa.
    pub fn se_ve(&self, monitor: &str) -> bool {
        self.datos.escritorio.monitor(monitor).is_some_and(|m| !m.lleno)
    }

    pub fn tic(&mut self, ahora: f64) -> bool {
        if !self.puesta && ahora > SIN_EL {
            self.puesta = true;
        }
        if self.ido.is_some_and(|i| ahora >= i + OLVIDO) {
            self.ido = None;
            self.datos.olvidar();
            return true;
        }
        false
    }

    pub fn proximo(&self) -> f64 {
        let puesta = if self.puesta { f64::INFINITY } else { SIN_EL + 0.01 };
        self.ido.map_or(puesta, |i| puesta.min(i + OLVIDO))
    }

    /// Acaba de verse algo colgando de la barra: lo siguiente sale sin esperar.
    fn seguido(&self, ahora: f64) -> bool {
        self.con_tarjeta || ahora < self.globo_visto + SEGUIDO
    }

    /// El chip con tarjeta que tiene el ratón encima, de dónde cuelga y desde cuándo toca verla.
    pub fn cuelga(&self, ahora: f64) -> Option<Cuelga> {
        self.vistas.iter().find_map(|(m, v)| {
            let (quien, desde) = v.encima.as_ref()?;
            let cosa = match quien {
                Quien::Musica => Cosa::Musica,
                Quien::Trabajo(_) => Cosa::Trabajos,
                Quien::Claude => Cosa::Claude,
                _ => return None,
            };
            let [centro, bajo] = self.colgar(v.sitios.iter().find(|l| l.quien == *quien)?);
            let sale = desde + if self.seguido(ahora) || self.globo.is_some() { 0.0 } else { RETARDO };
            Some(Cuelga { cosa, monitor: m.clone(), centro, bajo, sale })
        })
    }

    pub fn con_tarjeta(&mut self, si: bool, ahora: f64) {
        if self.con_tarjeta && !si {
            self.globo_visto = ahora;
        }
        self.con_tarjeta = si;
    }

    pub fn globo(&self) -> Option<&Globo> {
        self.globo.as_ref()
    }

    pub fn pedidos(&mut self) -> Vec<Pide> {
        std::mem::take(&mut self.pide)
    }

    pub fn fotos(&mut self) -> Vec<String> {
        let mut v: Vec<String> = self.vistas.values_mut().flat_map(|v| std::mem::take(&mut v.fotos)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Ya no están esos monitores.
    pub fn solo(&mut self, monitores: &[String]) {
        self.vistas.retain(|m, _| monitores.contains(m));
        if self.globo.as_ref().is_some_and(|g| !monitores.contains(&g.monitor)) {
            self.globo = None;
        }
    }

    pub fn estado(&self) -> Value {
        let m = |m: &String| {
            let v = &self.vistas[m];
            let sitios = v.sitios.iter().map(|l| json!([format!("{:?}", l.quien), l.r.left(), l.r.right()]));
            (m.clone(), Value::from(sitios.collect::<Vec<_>>()))
        };
        let globo = self.globo.as_ref().map(|g| json!({"title": g.cabeza, "rows": g.filas.len() + g.previas.len()}));
        json!({"shown": self.puesta, "quickshell": self.datos.con_el, "tip": globo, "data": self.datos.cosas,
               "chips": self.vistas.keys().map(m).collect::<serde_json::Map<_, _>>()})
    }

    // ---- pintar

    pub fn pintar(
        &mut self,
        z: &Zona,
        t: &Tinta,
        e: &Entrada,
        (monitor, fotos, espectro): (&str, &Fotos, &Espectro),
        ahora: f64,
    ) -> Pintada {
        let mut v = self.vistas.remove(monitor).unwrap_or_default();
        v.anim.empezar(ahora);
        v.espera = f64::INFINITY;
        self.atender(&mut v, e, monitor, ahora);
        let c = C { z, t, d: &self.datos, fotos, espectro, monitor, ahora };
        let sitios = repartir(&c, &mut v);
        v.sitios = sitios;
        for d in self.datos.dichos.values().filter(|d| d.hasta > ahora) {
            v.no_mas_tarde(d.hasta);
        }
        if self.datos.golpe.is_some_and(|g| ahora < g.desde + 0.86) {
            v.anim.sigue = true;
        }
        let globo = self.globo_de(z, &mut v, monitor, ahora);
        let mio = self.globo.as_ref().is_some_and(|g| g.monitor == monitor);
        if globo.is_some() || mio {
            if globo.is_none() {
                self.globo_visto = ahora;
            }
            self.globo = globo;
        }
        let espera = if v.anim.sigue { ahora } else { v.espera };
        let encima = v.encima.as_ref().is_some_and(|e| se_pulsa(&e.0));
        self.vistas.insert(monitor.to_owned(), v);
        Pintada { espera, encima }
    }

    // ---- el ratón

    fn atender(&mut self, v: &mut Vista, e: &Entrada, monitor: &str, ahora: f64) {
        let en = |v: &Vista, p: egui::Pos2| v.sitios.iter().find(|l| l.r.contains(p)).cloned();
        let sobre = e.raton.and_then(|p| en(v, p));
        let quien = sobre.as_ref().map(|l| l.quien.clone());
        if quien != v.encima.as_ref().map(|e| e.0.clone()) {
            v.encima = quien.clone().map(|q| (q, ahora));
            if matches!(quien, Some(Quien::Espacio(_) | Quien::Especial)) {
                self.preguntar(); // las medidas de sus ventanas pueden haber cambiado sin que lo haya contado
            }
            v.rueda = 0.0;
        }
        for p in &e.clics {
            if let Some(l) = en(v, *p) {
                self.pulsar(v, &l, monitor, ahora);
            }
        }
        for p in &e.derechos {
            if let Some(l) = en(v, *p) {
                self.derecho(&l, monitor);
            }
        }
        for p in &e.medios {
            if let Some(Lugar { quien: Quien::App(i), .. }) = en(v, *p) {
                self.abrir(v, i, ahora);
            }
        }
        if e.rueda != 0.0
            && let Some(q) = quien
        {
            if v.rueda * e.rueda < 0.0 {
                v.rueda = 0.0; // ha cambiado de sentido
            }
            v.rueda += e.rueda;
            let n = v.rueda.trunc();
            v.rueda -= n;
            if n != 0.0 {
                self.rodar(&q, n as i64, monitor);
            }
        }
    }

    /// El punto de la pantalla del que cuelga lo que sale de un chip.
    fn colgar(&self, l: &Lugar) -> [f32; 2] {
        let m = self.margen() as f32;
        [l.ancla.center().x + m, l.ancla.bottom() + m]
    }

    /// El centro del chip de ese panel, si está puesto.
    pub fn centro(&self, panel: &str, monitor: &str) -> Option<f32> {
        let quien = if panel == "tray" { Quien::Bandeja } else { Quien::Campana };
        let l = self.vistas.get(monitor)?.sitios.iter().find(|l| l.quien == quien)?;
        Some(self.colgar(l)[0])
    }

    fn decir(&mut self, que: Value) {
        self.pide.push(Pide::Decir(que));
    }

    fn panel(&mut self, cual: &str, l: &Lugar, monitor: &str) {
        let [x, y] = self.colgar(l);
        self.decir(json!({"bar": monitor, "do": "panel", "panel": cual, "x": x, "y": y}));
    }

    fn pulsar(&mut self, v: &mut Vista, l: &Lugar, monitor: &str, ahora: f64) {
        // El globo estorba para lo que se abra, y no vuelve hasta que se vuelva a entrar. Las tarjetas que se manejan, no.
        if let Some(e) = v.encima.as_mut().filter(|e| !matches!(e.0, Quien::Musica | Quien::Trabajo(_))) {
            e.1 = f64::INFINITY;
        }
        let suelto = |que: &str| json!({"bar": monitor, "do": que});
        match &l.quien {
            Quien::Reloj => self.panel("calendar", l, monitor),
            Quien::Campana => self.pide.push(Pide::Panel("notif", monitor.to_owned())),
            Quien::Bandeja => self.pide.push(Pide::Panel("tray", monitor.to_owned())),
            Quien::Musica => self.decir(suelto("play")),
            Quien::Volumen => self.decir(suelto("mute")),
            Quien::Micro => self.decir(suelto("mic")),
            Quien::Claude => self.decir(suelto("claude")),
            Quien::Novedades => self.decir(suelto("updates")),
            Quien::Trabajo(k) => self.decir(json!({"bar": monitor, "do": "job", "kind": k})),
            Quien::Espacio(n) => self.ir(*n),
            Quien::Especial => {
                let nombre = self.datos.escritorio.monitor(monitor).map(|m| m.especial.replace("special:", ""));
                let n = nombre.unwrap_or_default();
                let lua = format!("hl.dsp.workspace.toggle_special({})", json!(n));
                self.pide.push(Pide::Hypr(lua, format!("togglespecialworkspace {n}")));
            }
            Quien::App(i) => {
                let suya = self.datos.accesos().get(*i).and_then(|a| Some(self.datos.suyas(&a.2).first()?.direccion));
                match suya {
                    Some(d) => {
                        let lua = format!("hl.dsp.focus({{ window = \"address:0x{d:x}\" }})");
                        self.pide.push(Pide::Hypr(lua, format!("focuswindow address:0x{d:x}")));
                    }
                    None => self.abrir(v, *i, ahora),
                }
            }
            _ => {}
        }
    }

    fn abrir(&mut self, v: &mut Vista, i: usize, ahora: f64) {
        let accesos = self.datos.accesos();
        let orden = accesos.get(i).and_then(|a| self.datos.entradas.de(&a.0)?.abrir());
        if let Some(o) = orden {
            v.abriendo.insert(i, ahora);
            self.pide.push(Pide::Lanzar(Box::new(o)));
        }
    }

    fn ir(&mut self, n: i64) {
        self.pide.push(Pide::Hypr(format!("hl.dsp.focus({{ workspace = {n} }})"), format!("workspace {n}")));
    }

    fn derecho(&mut self, l: &Lugar, monitor: &str) {
        match &l.quien {
            Quien::Reloj => self.datos.reloj.otro(1),
            Quien::Campana => self.pide.push(Pide::NoMolestar),
            Quien::Volumen => self.panel("mixer", l, monitor),
            Quien::Trabajo(k) => self.decir(json!({"bar": monitor, "do": "jobCancel", "kind": k})),
            _ => {}
        }
    }

    /// `n`: hacia arriba, positivo.
    fn rodar(&mut self, q: &Quien, n: i64, monitor: &str) {
        match q {
            Quien::Reloj => self.datos.reloj.otro(-n.signum()),
            Quien::Volumen => self.decir(json!({"bar": monitor, "do": "volume", "steps": n})),
            Quien::Musica => self.decir(json!({"bar": monitor, "do": if n > 0 { "previous" } else { "next" }})),
            Quien::Trabajo(k) => self.decir(json!({"bar": monitor, "do": "jobWheel", "kind": k, "steps": n})),
            Quien::Espacio(_) | Quien::Especial => {
                let v = self.datos.escritorio.numeros(monitor, &self.datos.ajustes);
                let activo = self.datos.escritorio.monitor(monitor).map_or(-1, |m| m.activo);
                if let Some(a) = siguiente(&v, activo, n) {
                    self.ir(a);
                }
            }
            _ => {}
        }
    }

    // ---- los globos

    fn globo_de(&self, z: &Zona, v: &mut Vista, monitor: &str, ahora: f64) -> Option<Globo> {
        let (quien, desde) = v.encima.clone()?;
        let abierto = self.globo.as_ref().filter(|g| g.monitor == monitor);
        let seguido = abierto.is_some() || self.seguido(ahora);
        let sale = desde + if seguido { 0.0 } else { RETARDO };
        // Mientras se ve no se vuelve a contar el tiempo.
        if ahora < sale && abierto.is_none_or(|g| g.quien != quien) {
            v.no_mas_tarde(sale);
            return None;
        }
        if desde == f64::INFINITY {
            return None;
        }
        let ancla = v.sitios.iter().find(|l| l.quien == quien)?;
        let [centro, bajo] = self.colgar(ancla);
        let mut g = Globo { monitor: monitor.into(), centro, bajo, ..Default::default() };
        g.quien = quien.clone();
        g.vacio = "Vacío";
        self.contenido(&quien, &mut g, monitor)?;
        g.medir(z);
        Some(g)
    }

    /// Lo que dice el globo de cada cosa. `None` si no lleva.
    fn contenido(&self, q: &Quien, g: &mut Globo, monitor: &str) -> Option<()> {
        let d = &self.datos;
        let suelta = |s: String| Fila { dibujo: None, texto: s };
        let ventanas = |g: &mut Globo, es: &dyn Fn(&Ventana) -> bool| {
            g.previas = d.escritorio.ventanas.iter().filter(|v| es(v)).map(|v| d.previa(v)).collect();
        };
        match q {
            Quien::Reloj => {
                g.cabeza = "Calendario".into();
                let que = d.de("next").as_str().filter(|_| d.hay("next"))?;
                g.filas.push(Fila { dibujo: Some(Dibujo::Letra('\u{f00ed}')), texto: format!("Próximo: {que}") });
            }
            Quien::Espacio(n) => {
                g.cabeza = format!("Escritorio {n}");
                ventanas(g, &|v| v.espacio == *n);
            }
            Quien::Especial => {
                let nombre = d.escritorio.monitor(monitor).map(|m| m.especial.clone()).filter(|e| !e.is_empty())?;
                let corto = crate::espacios::nombre(&nombre);
                g.cabeza = if corto == "S" { "Escritorio especial".into() } else { corto };
                ventanas(g, &|v| v.nombre_espacio == nombre);
            }
            Quien::App(i) => {
                let accesos = d.accesos();
                let a = accesos.get(*i)?;
                (g.cabeza, g.vacio) = (a.1.clone(), "No está abierto");
                g.filas = d.suyas(&a.2).into_iter().map(|v| d.fila(v)).collect();
            }
            Quien::Volumen if d.panel(monitor) != "mixer" => {
                g.cabeza = "Salida de audio".into();
                let bateria = d.de("volume")["battery"].as_f64().filter(|b| *b >= 0.0);
                let bateria = bateria.map_or(String::new(), |b| format!("  {:.0}%", b * 100.0));
                g.filas.push(suelta(format!("{}{bateria}", d.texto("volume", "name"))));
            }
            Quien::Micro => {
                g.cabeza = "Micrófono".into();
                g.filas.push(Fila { dibujo: Some(Dibujo::Letra('\u{f036c}')), texto: d.texto("mic", "name").into() });
            }
            Quien::Bateria => {
                let v = d.de("battery").as_array()?;
                let sin = |e: &Value| e["level"].as_f64().unwrap_or(-1.0) < 0.0;
                g.cabeza = if v.iter().any(sin) { "Dispositivos" } else { "Batería" }.into();
                g.filas = v
                    .iter()
                    .map(|e| {
                        let nivel = e["level"].as_f64().unwrap_or(-1.0) * 100.0;
                        let cargando = if e["charging"] == true { "  (cargando)" } else { "" };
                        let que = if sin(e) {
                            e["note"].as_str().unwrap_or("").into()
                        } else {
                            format!("{nivel:.0}%{cargando}")
                        };
                        let dibujo = e["glyph"].as_str().and_then(|s| s.chars().next()).map(Dibujo::Letra);
                        Fila { dibujo, texto: format!("{}  {que}", e["name"].as_str().unwrap_or("")) }
                    })
                    .collect();
            }
            Quien::Procesador => {
                g.cabeza = "Procesador".into();
                g.filas.push(suelta(format!("Uso  {}%", d.numero("sys", "cpu"))));
                g.filas.push(suelta(format!("Temperatura  {} °C", d.numero("sys", "temp"))));
            }
            Quien::Grafica => {
                let n = |k: &str| d.numero("gpu", k);
                g.cabeza = "Gráficos".into();
                g.filas.push(suelta(format!("Uso  {}%", n("gpu"))));
                g.filas.push(suelta(format!("VRAM  {:.1} / {:.0} GiB", n("used") / 1024.0, n("total") / 1024.0)));
                g.filas.push(suelta(format!("Temperatura  {} °C", n("temp"))));
            }
            Quien::Memoria => {
                g.cabeza = "Memoria".into();
                g.filas.push(suelta(format!("En uso  {} GiB", d.texto("sys", "mem"))));
            }
            Quien::Red => {
                g.cabeza = "Red".into();
                g.filas.push(suelta(format!("Bajada  {}", chips::ritmo(d.numero("sys", "rx")))));
                g.filas.push(suelta(format!("Subida  {}", chips::ritmo(d.numero("sys", "tx")))));
                let ip = d.texto("sys", "ip").split('/').next().unwrap_or("");
                g.filas.push(suelta(format!("IP  {}", if ip.is_empty() { "—" } else { ip })));
            }
            Quien::Novedades => {
                let n = d.numero("updates", "count");
                g.cabeza = format!("{n} actualizaci{}", if n == 1.0 { "ón" } else { "ones" });
                let v = d.de("updates")["lines"].as_array()?;
                g.filas = v.iter().filter_map(|l| l.as_str()).map(|l| suelta(l.into())).collect();
            }
            _ => return None,
        }
        Some(())
    }
}

/// El espacio al que se va con la rueda, sin dar la vuelta. Hacia abajo, el siguiente.
fn siguiente(v: &[i64], activo: i64, n: i64) -> Option<i64> {
    let ultimo = v.len() as i64 - 1;
    // Si no es de los de aquí, desde el extremo más cercano.
    let i = v.iter().position(|a| *a == activo).map_or(if n < 0 { -1 } else { ultimo + 1 }, |i| i as i64);
    let a = *v.get((i - n).clamp(0, ultimo.max(0)) as usize)?;
    (a != activo).then_some(a)
}

fn se_pulsa(q: &Quien) -> bool {
    use Quien::*;
    !matches!(q, Bateria | Red | Procesador | Grafica | Memoria | Mayusculas)
}

/// Lo que hay delante de cada chip. El hueco del que se está recogiendo se cierra con él, sin saltar al final.
fn huecos(v: &[Pieza], entre: f32) -> Vec<f32> {
    let mut antes = 0.0f32;
    v.iter()
        .map(|p| {
            let hueco = entre * p.parte * antes;
            antes = antes.max(p.parte);
            hueco
        })
        .collect()
}

/// Pinta el fondo y las tres zonas, y dice dónde ha quedado cada cosa.
fn repartir(c: &C, v: &mut Vista) -> Vec<Lugar> {
    let (z, t, d) = (c.z, c.t, c.d);
    let (ancho, islas, flota) = (z.todo.width(), d.islas(), d.flota());
    let orilla = if islas { 10.0 } else { 12.0 };
    let hacer = |v: &mut Vista, zona: &str| -> Vec<Pieza> {
        let ids = d.zona(c.monitor, zona);
        ids.iter().filter_map(|id| chips::hacer(c, v, id, zona == "center")).filter(|p| p.se_ve()).collect()
    };
    let izquierda = hacer(v, "left");
    let centro = hacer(v, "center");
    let derecha = hacer(v, "right");

    let relleno = t.barra_flota();
    let isla = |r: Rect| z.superficie(r, REDONDEO, relleno, t.linea());
    if flota {
        isla(caja(0.0, 0.0, ancho, ALTO));
    } else if !islas {
        z.rect(caja(0.0, 0.0, ancho, ALTO), 0.0, t.barra_pegada());
        z.rect(caja(0.0, ALTO - 1.0, ancho, 1.0), 0.0, t.linea());
        let suave = |x: f32| t.acento.gamma_multiply(0.65 * 0.6 * (1.0 - (x / ancho * 2.0 - 1.0).abs()));
        for i in 0..2 {
            let [a, b] = [i as f32, i as f32 + 1.0].map(|n| n * ancho / 2.0);
            let mut m = egui::Mesh::default();
            for x in [a, b] {
                m.colored_vertex(pos2(x, ALTO - 2.0), suave(x));
                m.colored_vertex(pos2(x, ALTO), suave(x));
            }
            m.add_triangle(0, 1, 2);
            m.add_triangle(2, 1, 3);
            z.poner(m);
        }
    }
    let mut sitios = Vec::new();

    // Izquierda: los anchos ya se mueven solos, y las posiciones salen de ellos.
    let mut fin = orilla;
    let mut puestas = Vec::new();
    for (hueco, p) in huecos(&izquierda, 20.0).into_iter().zip(izquierda) {
        let x = fin + hueco;
        fin = x + p.ancho;
        puestas.push((x, p));
    }
    if islas && !puestas.is_empty() {
        isla(caja(0.0, 0.0, fin + 10.0, ALTO));
    }
    for (x, p) in puestas {
        p.pintar(c, x, &mut sitios);
    }

    // Centro: en medio de verdad; los accesos directos flotan en el hueco de su izquierda.
    let (sueltas, centro): (Vec<_>, Vec<_>) = centro.into_iter().partition(|p| p.flota);
    let mide: f32 = centro.iter().map(|p| p.ancho).sum();
    let desde = (ancho - mide) / 2.0;
    if islas && mide > 1.0 {
        isla(caja(desde - 10.0, 0.0, mide + 20.0, ALTO));
    }
    let mut x = desde;
    for p in centro {
        let a = p.ancho;
        p.pintar(c, x, &mut sitios);
        x += a;
    }
    for p in sueltas {
        // Si no cabe con holgura, se arrima a la izquierda antes que montarse en los espacios.
        let libre = desde - fin - p.ancho;
        let x = fin + if libre >= 40.0 { libre / 2.0 } else { (libre - 12.0).clamp(6.0, 20.0) };
        if islas && p.ancho > 1.0 {
            isla(caja(x - 10.0, 0.0, p.ancho + 20.0, ALTO));
        }
        p.pintar(c, x, &mut sitios);
    }

    // Derecha: pegada a su borde. Lo que crece empuja hacia la izquierda.
    let juntos = d.juntos();
    let entre = if juntos { 1.0 } else { 4.0 };
    let huecos = huecos(&derecha, entre);
    let mide = derecha.iter().map(|p| p.ancho).sum::<f32>() + huecos.iter().sum::<f32>();
    let borde = if juntos { DENTRO } else { orilla };
    let mut x = ancho - borde - mide;
    let (relleno, alto, redondeo) = if islas { (4.0, ALTO, REDONDEO) } else { (0.0, ALTO - 8.0, 6.0) };
    let arriba = (ALTO - alto) / 2.0;
    if islas && mide > 1.0 {
        let p = if juntos { relleno } else { 10.0 };
        isla(caja(x - p, 0.0, mide + 2.0 * p, ALTO));
    } else if juntos && mide > 1.0 {
        let r = caja(x, arriba, mide, alto);
        z.poner(RectShape::new(r, redondeo, t.sutil(), egui::Stroke::new(1.0, t.linea()), egui::StrokeKind::Inside));
        z.opaca(0.5).brillo(r, redondeo, t.sutil(), t.linea());
    }
    let n = derecha.len();
    for (i, (hueco, p)) in huecos.into_iter().zip(derecha).enumerate() {
        x += hueco;
        let (a, alfa) = (p.ancho, p.alfa);
        let (primera, ultima) = (i == 0, i + 1 == n);
        let caliente = v.anim.hacia(("fondo", p.nombre.clone()), p.caliente as u8 as f32, 0.16, Curva::Salir);
        if p.con_fondo {
            let zz = z.opaca(alfa);
            if juntos {
                let de = if primera { x - (relleno - 1.0).max(0.0) } else { x };
                let hasta = x + a + if ultima { (relleno - 1.0).max(0.0) } else { 0.0 };
                let r = Rect::from_min_max(pos2(de, arriba + 1.0), pos2(hasta, arriba + alto - 1.0));
                let r5 = |si: bool| if si { (redondeo - 1.0) as u8 } else { 0 };
                let esquinas = CornerRadius { nw: r5(primera), sw: r5(primera), ne: r5(ultima), se: r5(ultima) };
                let tinte = p.tinte.map(|c| crate::color::con_alfa(c, 0.3 + 0.12 * caliente));
                let color = tinte.unwrap_or_else(|| crate::color::con_alfa(t.texto, 0.12 * caliente));
                zz.poner(RectShape::filled(r, esquinas, color));
            } else {
                let r = caja(x, (ALTO - 22.0) / 2.0, a, 22.0);
                let color = p.tinte.map_or_else(
                    || crate::color::entre(t.sutil(), t.encima(), caliente),
                    |c| crate::color::con_alfa(c, 0.3 + 0.12 * caliente),
                );
                zz.rect(r, 8.0, color);
                zz.opaca(0.5).brillo(r, 8.0, color, t.linea());
            }
        }
        if juntos && !primera {
            z.opaca(alfa).rect(caja(x - 1.0, arriba + 1.0, 1.0, alto - 2.0), 0.0, t.linea());
        }
        p.pintar(c, x, &mut sitios);
        x += a;
    }
    // La hora cambia sola, y lo que suena avanza.
    let tic = if d.reloj.con_segundos() || (d.hay("media") && d.si("media", "playing")) { 1.0 } else { 60.0 };
    v.no_mas_tarde(c.ahora + reloj::falta(tic));
    sitios.iter_mut().for_each(|l| l.r = Rect::from_min_size(pos2(l.r.left(), -4.0), vec2(l.r.width(), ALTO + 8.0)));
    sitios
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_rueda_no_da_la_vuelta() {
        let v = [1, 3, 4];
        assert_eq!((siguiente(&v, 1, -1), siguiente(&v, 1, 1), siguiente(&v, 3, 1)), (Some(3), None, Some(1)));
        assert_eq!((siguiente(&v, 1, -5), siguiente(&v, 4, -1)), (Some(4), None));
        assert_eq!((siguiente(&v, 9, -1), siguiente(&v, 9, 1), siguiente(&[], 1, 1)), (Some(1), Some(4), None));
    }

    #[test]
    fn el_hueco_se_cierra_con_su_chip() {
        let con = |partes: &[f32]| {
            let v: Vec<Pieza> = partes
                .iter()
                .map(|parte| {
                    let mut p = Pieza::nueva("x", 10.0, |_, _, _, _| {});
                    p.parte = *parte;
                    p
                })
                .collect();
            huecos(&v, 20.0)
        };
        assert_eq!(con(&[1.0, 1.0, 1.0]), [0.0, 20.0, 20.0]);
        assert_eq!(con(&[1.0, 0.0, 1.0]), [0.0, 0.0, 20.0]); // el de en medio
        assert_eq!(con(&[0.0, 1.0]), [0.0, 0.0]); // el primero
        assert_eq!(con(&[1.0, 0.25]), [0.0, 5.0]); // el último
        assert!(con(&[]).is_empty());
    }

    #[test]
    fn guarda_lo_que_se_va_y_cuenta_lo_que_cambia() {
        let mut b = Barra::default();
        let mut vol = |v: f32, m: bool, t: f64| {
            b.sabe("volume", &json!({"volume": v, "muted": m, "name": "x"}), t) && b.sabe("caps", &m.into(), t)
        };
        assert!(vol(0.5, false, 1.0) && vol(0.6, true, 1.5));
        assert!(!vol(0.6, true, 1.6)); // lo mismo no es un cambio
        assert!(b.datos.golpe.is_none() && b.datos.dichos.is_empty()); // acaba de empezar
        b.sabe("volume", &json!({"volume": 0.5, "muted": false, "name": "x"}), 9.0);
        b.sabe("caps", &false.into(), 9.0);
        assert!(b.datos.golpe.is_some_and(|g| !g.sube && g.en(9.16) > 0.99 && g.en(9.9) < 0.01));
        assert_eq!(b.datos.dichos[&Quien::Volumen].texto, "Activado");
        assert!(b.datos.hay("volume") && !b.datos.hay("caps"));
        assert!(b.sabe("volume", &Value::Null, 10.0) && !b.sabe("volume", &Value::Null, 10.0));
        assert!(!b.datos.hay("volume") && b.datos.numero("volume", "volume") == 0.5);
        assert!(b.sabe("volume", &json!({"volume": 0.5, "muted": false, "name": "x"}), 11.0)); // ha vuelto igual
        assert!(b.datos.hay("volume"));
    }

    #[test]
    fn sin_quickshell_solo_se_olvida_lo_suyo() {
        let mut b = Barra::default();
        b.con_el();
        b.sabe("volume", &json!({"volume": 0.5}), 0.0);
        assert!(b.llega(&json!({"bar": {"panel": {"A": "mixer"}, "volume": null}}), 1.0));
        assert!(b.datos.hay("volume") && b.datos.panel("A") == "mixer"); // el volumen ya no es cosa suya
        assert!(!b.llega(&json!({"text": "otra cosa"}), 1.0));
        b.sin_el(2.0);
        assert!(!b.tic(3.0) && b.tic(2.0 + OLVIDO));
        assert!(b.datos.hay("volume") && b.datos.panel("A").is_empty());
    }

    #[test]
    fn los_trabajos_van_por_clases() {
        let mut b = Barra::default();
        b.sabe(
            "jobs",
            &json!([{"kind": "download", "key": "a"}, {"kind": "download", "key": "b"}, {"kind": "timer"}]),
            0.0,
        );
        b.sabe("jobs", &json!([{"kind": "timer"}]), 1.0);
        let t = &b.datos.trabajos;
        assert!(t["download"].0.len() == 2 && !t["download"].1 && t["timer"].1);
    }

    #[test]
    fn el_reparto_sale_de_los_ajustes() {
        let mut d = Datos {
            ajustes: json!({"bar": {"layout": {"default": {"left": ["clock"]}, "A": {"left": []}}}}),
            ..Default::default()
        };
        assert_eq!((d.zona("A", "left").len(), d.zona("B", "left").len(), d.zona("B", "right").len()), (0, 1, 0));
        d.ajustes = Value::Null;
        assert_eq!((d.zona("A", "right").len(), d.accesos().len()), (13, 0));
    }
}
