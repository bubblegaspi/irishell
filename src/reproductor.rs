//! Lo que suena, por MPRIS: qué programa manda, qué canción lleva y por dónde va. Lo que se le pide se hace en otro hilo.

use crate::bus::{Bus, PROPIEDADES, Suceso};
use crate::reloj::ms;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;
use zbus::{ObjectPath, Variant, block_on};

pub const PREFIJO: &str = "org.mpris.MediaPlayer2.";
pub const RUTA: &str = "/org/mpris/MediaPlayer2";
pub const SUENA: &str = "org.mpris.MediaPlayer2.Player";
const APP: &str = "org.mpris.MediaPlayer2";
/// Al cambiar de canción, muchos dicen un momento por dónde iba la otra: se les vuelve a preguntar.
const SE_ASIENTA: Duration = Duration::from_millis(900);

/// Un programa que suena, o que podría.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Estado {
    /// Su nombre único en el bus.
    pub quien: String,
    nombre: String,
    suena: bool,
    /// Cómo llama a la canción, para poder ir a un punto de ella.
    pista: Option<String>,
    titulo: String,
    artista: String,
    foto: String,
    /// En segundos.
    largo: f64,
    va: Option<f64>,
    /// Cuándo iba por ahí, en milisegundos.
    en: f64,
    puede: Puede,
    azar: Option<bool>,
    repite: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Puede {
    ir: bool,
    anterior: bool,
    siguiente: bool,
    seguir: bool,
    parar: bool,
}

fn texto(v: Option<&Variant<'_>>) -> String {
    match v {
        Some(Variant::Str(s)) => s.to_string(),
        Some(Variant::ObjectPath(s)) => s.to_string(),
        Some(Variant::Variant(v)) => texto(Some(v)),
        Some(Variant::Array(a)) => {
            a.inner().iter().map(|v| texto(Some(v))).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
        }
        _ => String::new(),
    }
}

/// Cada uno da los números del tipo que quiere.
fn numero(v: Option<&Variant<'_>>) -> Option<f64> {
    Some(match v? {
        Variant::I64(n) => *n as f64,
        Variant::U64(n) => *n as f64,
        Variant::I32(n) => *n as f64,
        Variant::U32(n) => *n as f64,
        Variant::F64(n) => *n,
        Variant::Variant(v) => return numero(Some(v)),
        _ => return None,
    })
}

fn cierto(v: Option<&Variant<'_>>) -> Option<bool> {
    match v? {
        Variant::Bool(b) => Some(*b),
        Variant::Variant(v) => cierto(Some(v)),
        _ => None,
    }
}

impl Estado {
    fn de(quien: &str, nombre: String, p: &HashMap<String, Variant<'_>>) -> Self {
        let mut cancion: HashMap<&str, &Variant<'_>> = HashMap::new();
        if let Some(Variant::Dict(d)) = p.get("Metadata") {
            cancion.extend(
                d.iter().filter_map(|(k, v)| if let Variant::Str(k) = k { Some((k.as_str(), v)) } else { None }),
            );
        }
        let c = |k: &str| cancion.get(k).copied();
        let si = |k: &str| cierto(p.get(k)).unwrap_or(false);
        let manda = cierto(p.get("CanControl")).unwrap_or(true);
        Self {
            quien: quien.to_owned(),
            nombre,
            suena: texto(p.get("PlaybackStatus")) == "Playing",
            pista: Some(texto(c("mpris:trackid"))).filter(|s| s.starts_with('/')),
            titulo: texto(c("xesam:title")),
            artista: texto(c("xesam:artist")),
            foto: texto(c("mpris:artUrl")),
            largo: numero(c("mpris:length")).map_or(0.0, |n| (n / 1e6).max(0.0)),
            va: numero(p.get("Position")).map(|n| (n / 1e6).max(0.0)),
            en: ms(),
            puede: Puede {
                ir: manda && si("CanSeek"),
                anterior: manda && si("CanGoPrevious"),
                siguiente: manda && si("CanGoNext"),
                seguir: manda && si("CanPlay"),
                parar: manda && si("CanPause"),
            },
            azar: cierto(p.get("Shuffle")).filter(|_| manda),
            repite: Some(texto(p.get("LoopStatus"))).filter(|s| manda && !s.is_empty()),
        }
    }

    /// Por dónde irá en ese momento.
    fn ira(&self, ms: f64) -> f64 {
        self.va.unwrap_or(0.0) + if self.suena { (ms - self.en).max(0.0) / 1000.0 } else { 0.0 }
    }

    fn valor(&self) -> Value {
        let titulo =
            if self.artista.is_empty() { self.titulo.clone() } else { format!("{} - {}", self.artista, self.titulo) };
        let p = self.puede;
        let repite = self.repite.as_deref().map(|r| match r {
            "Track" => "track",
            "Playlist" => "playlist",
            _ => "none",
        });
        json!({"text": titulo, "playing": self.suena, "art": self.foto, "len": self.largo, "pos": self.va.unwrap_or(0.0), "at": self.en,
            "title": self.titulo, "artist": if self.artista.is_empty() { &self.nombre } else { &self.artista },
            "seek": p.ir && self.va.is_some(), "previous": p.anterior, "next": p.siguiente,
            "toggle": if self.suena { p.parar } else { p.seguir }, "shuffle": self.azar, "loop": repite})
    }
}

/// Todos los que hay, en el orden en el que llegaron.
#[derive(Default)]
pub struct Reproductores(Vec<Estado>);

impl Reproductores {
    /// Uno nuevo, o que ha cambiado. Devuelve si hay que volver a preguntarle dentro de un momento.
    pub fn llega(&mut self, mut e: Estado) -> bool {
        let Some(a) = self.0.iter_mut().find(|a| a.quien == e.quien) else {
            self.0.push(e);
            return false;
        };
        let otra = a.titulo != e.titulo || a.pista != e.pista;
        // Una canción nueva empieza en 0, aunque aún diga por dónde iba la otra.
        if otra && e.va.is_some_and(|v| v > 2.0 && (v - a.ira(e.en)).abs() < 3.0) {
            e.va = Some(0.0);
        }
        *a = e;
        otra
    }

    pub fn se_va(&mut self, quien: &str) {
        self.0.retain(|e| e.quien != quien);
    }

    /// El que suena, o el primero que tenga una canción.
    pub fn manda(&self) -> Option<&Estado> {
        let con_titulo = || self.0.iter().filter(|e| !e.titulo.is_empty());
        con_titulo().find(|e| e.suena).or_else(|| con_titulo().next())
    }

    pub fn valor(&self) -> Value {
        self.manda().map_or(Value::Null, Estado::valor)
    }

    /// Lo que se pulsa en la barra o en la tarjeta. `false` si no era para él.
    pub fn hacer(&mut self, que: &Value, bus: Option<&Bus>) -> bool {
        let cual = que["do"].as_str().unwrap_or("");
        if !["play", "previous", "next", "seek", "shuffle", "loop"].contains(&cual) {
            return false;
        }
        let Some(quien) = self.manda().map(|e| e.quien.clone()) else { return true };
        let Some(e) = self.0.iter_mut().find(|e| e.quien == quien) else { return true };
        let Some(m) = e.orden(cual, que["to"].as_f64()) else { return true };
        if let (Mando::Ir(_, _, a), Some(v)) = (&m, &mut e.va) {
            (*v, e.en) = (*a, ms()); // sin esperar a que lo diga
        }
        if let Some(b) = bus {
            b.mandar_a(&quien, m);
        }
        true
    }
}

/// Lo que se le pide a uno.
#[derive(Clone, PartialEq, Debug)]
pub enum Mando {
    Llamar(&'static str),
    /// La canción, cuánto hay que moverse, y a qué segundo.
    Ir(Option<String>, f64, f64),
    Azar(bool),
    Repetir(&'static str),
}

impl Estado {
    fn orden(&self, cual: &str, a: Option<f64>) -> Option<Mando> {
        let p = self.puede;
        match cual {
            "play" => (if self.suena { p.parar } else { p.seguir }).then_some(Mando::Llamar("PlayPause")),
            "previous" => p.anterior.then_some(Mando::Llamar("Previous")),
            "next" => p.siguiente.then_some(Mando::Llamar("Next")),
            "seek" => {
                let a = a.filter(|_| p.ir && self.va.is_some())?;
                Some(Mando::Ir(self.pista.clone(), a - self.ira(ms()), a))
            }
            "shuffle" => self.azar.map(|si| Mando::Azar(!si)),
            "loop" => self.repite.as_deref().map(|r| {
                Mando::Repetir(match r {
                    "None" => "Playlist",
                    "Playlist" => "Track",
                    _ => "None",
                })
            }),
            _ => None,
        }
    }
}

impl Bus {
    fn mandar_a(&self, quien: &str, m: Mando) {
        let quien = quien.to_owned();
        self.aparte(async move |b| {
            let (con, q) = (&b.con, Some(quien.as_str()));
            let micros = |s: f64| (s * 1e6) as i64;
            match m {
                Mando::Llamar(que) => _ = con.call_method(q, RUTA, Some(SUENA), que, &()).await?,
                Mando::Ir(Some(pista), _, a) => {
                    let pista = ObjectPath::try_from(pista)?;
                    con.call_method(q, RUTA, Some(SUENA), "SetPosition", &(pista, micros(a))).await?;
                }
                Mando::Ir(None, cuanto, _) => {
                    con.call_method(q, RUTA, Some(SUENA), "Seek", &(micros(cuanto),)).await?;
                }
                Mando::Azar(si) => {
                    con.call_method(q, RUTA, Some(PROPIEDADES), "Set", &(SUENA, "Shuffle", Variant::from(si))).await?;
                }
                Mando::Repetir(como) => {
                    let que = (SUENA, "LoopStatus", Variant::from(como));
                    con.call_method(q, RUTA, Some(PROPIEDADES), "Set", &que).await?;
                }
            }
            Ok(())
        });
    }

    /// Vuelve a preguntarle por dónde va: hay quien no avisa cuando salta.
    pub fn otra_vez_suena(&self, r: &Reproductores) {
        if let Some(e) = r.manda() {
            self.preguntar_a(&e.quien);
        }
    }

    pub fn preguntar_a(&self, quien: &str) {
        _ = self.suenan.send(quien.to_owned());
    }

    pub fn preguntar_luego(&self, quien: String) {
        let suenan: Sender<String> = self.suenan.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SE_ASIENTA);
            _ = suenan.send(quien);
        });
    }

    /// Pregunta a cada uno cómo está, de uno en uno: lo último que se sabe es siempre lo último que ha dicho.
    pub(crate) fn preguntar_por_la_musica(self, recibe: Receiver<String>) {
        while let Ok(primero) = recibe.recv() {
            let mut toca = vec![primero];
            for q in recibe.try_iter() {
                if !toca.contains(&q) {
                    toca.push(q);
                }
            }
            for q in toca {
                // El que se acaba de ir también llega aquí: no es un fallo.
                if let Ok(e) = block_on(self.como_suena(&q)) {
                    _ = self.manda.send(Suceso::Suena(e));
                }
            }
        }
    }

    async fn como_suena(&self, quien: &str) -> zbus::Result<Estado> {
        let q = Some(quien);
        let nombre = self.con.call_method(q, RUTA, Some(PROPIEDADES), "Get", &(APP, "Identity")).await;
        let nombre = nombre.ok().and_then(|r| Some(texto(Some(&r.body().deserialize::<Variant<'_>>().ok()?))));
        let r = self.con.call_method(q, RUTA, Some(PROPIEDADES), "GetAll", &(SUENA,)).await?;
        let cuerpo = r.body();
        Ok(Estado::de(quien, nombre.unwrap_or_default(), &cuerpo.deserialize()?))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn uno(quien: &str, titulo: &str, suena: bool, va: f64) -> Estado {
        let puede = Puede { ir: true, anterior: true, siguiente: true, seguir: true, parar: true };
        let repite = Some("Playlist".to_owned());
        let (quien, titulo) = (quien.to_owned(), titulo.to_owned());
        Estado { quien, titulo, suena, va: Some(va), en: ms(), puede, repite, largo: 200.0, ..Default::default() }
    }

    #[test]
    fn manda_el_que_suena() {
        let mut r = Reproductores::default();
        assert!(r.valor().is_null());
        r.llega(uno(":1", "", false, 0.0));
        r.llega(uno(":2", "Una", false, 0.0));
        r.llega(uno(":3", "Otra", true, 0.0));
        assert_eq!(r.valor()["title"], "Otra");
        r.se_va(":3");
        assert_eq!(r.valor()["title"], "Una");
    }

    #[test]
    fn una_cancion_nueva_empieza_en_cero() {
        let mut r = Reproductores::default();
        r.llega(uno(":1", "Una", true, 90.0));
        assert!(r.llega(uno(":1", "Otra", true, 90.2)));
        assert_eq!(r.valor()["pos"], 0.0);
        assert!(!r.llega(uno(":1", "Otra", true, 90.2))); // ya no es nueva: será verdad
        assert_eq!(r.valor()["pos"], 90.2);
    }

    #[test]
    fn cada_boton_pide_lo_suyo() {
        let mut e = uno(":1", "Una", true, 10.0);
        assert_eq!(e.orden("play", None), Some(Mando::Llamar("PlayPause")));
        assert_eq!(e.orden("loop", None), Some(Mando::Repetir("Track")));
        assert_eq!(e.orden("shuffle", None), None); // no lo tiene
        assert!(matches!(e.orden("seek", Some(50.0)), Some(Mando::Ir(None, c, 50.0)) if (c - 40.0).abs() < 0.1));
        e.puede.parar = false;
        assert_eq!(e.orden("play", None), None);
        let mut r = Reproductores(vec![e]);
        assert!(r.hacer(&json!({"do": "seek", "to": 70.0}), None) && !r.hacer(&json!({"do": "mute"}), None));
        assert_eq!(r.valor()["pos"], 70.0);
    }

    #[test]
    fn entiende_lo_que_dicen() {
        let v = HashMap::from([
            ("xesam:title", Variant::from("Una")),
            ("mpris:length", Variant::from(125_000_000u64)),
            ("xesam:artist", Variant::from(vec!["Ana", "Luis"])),
        ]);
        let p = HashMap::from([
            ("Metadata".to_owned(), Variant::from(v)),
            ("PlaybackStatus".to_owned(), Variant::from("Playing")),
            ("Position".to_owned(), Variant::from(3_000_000i64)),
        ]);
        let v = Estado::de(":1", "Mpv".into(), &p).valor();
        assert_eq!((&v["text"], &v["len"], &v["pos"]), (&json!("Ana, Luis - Una"), &json!(125.0), &json!(3.0)));
        assert_eq!((&v["shuffle"], &v["loop"], &v["seek"]), (&Value::Null, &Value::Null, &json!(false)));
    }
}
