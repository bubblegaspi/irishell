//! Lo que está en marcha: la grabación de la pantalla, los temporizadores, las descargas y la actualización del sistema.
//!
//! Los temporizadores están en un archivo (`~/.cache/osd-timers.json`) que comparte con Quickshell. Con él en marcha los
//! lleva él, y aquí solo se leen; sin él, se cambian y suenan desde aquí.

use crate::campana::escribir;
use serde_json::{Value, json};
use std::path::PathBuf;

pub const ARCHIVO: &str = "osd-timers.json";
const MINUTO: f64 = 60_000.0;
const DIA: f64 = 24.0 * 60.0 * MINUTO;
/// En los últimos segundos se ve en rojo.
const ACABA: f64 = 10_000.0;

#[derive(Default)]
pub struct Trabajos {
    /// El programa que graba, y desde cuándo.
    graba: Option<(i32, f64)>,
    temporizadores: Vec<Tempo>,
    descargas: Vec<Value>,
    /// Los paquetes puestos y los que había por poner, si se está actualizando desde aquí.
    pub instala: Option<(u32, u32)>,
    /// Los que solo lleva Quickshell.
    de_el: Vec<Value>,
}

/// Todo en milisegundos.
#[derive(Clone, PartialEq, Debug)]
struct Tempo {
    id: String,
    rotulo: String,
    total: f64,
    cuando: Cuando,
    /// `work` o `rest`, si es de un pomodoro, y por cuál va.
    fase: String,
    vuelta: i64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cuando {
    Acaba(f64),
    /// En pausa, con lo que le queda.
    Queda(f64),
}

impl Tempo {
    fn leer(v: &Value) -> Option<Self> {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
        let n = |k: &str| v[k].as_f64().filter(|n| *n > 0.0);
        let cuando = n("left").map(Cuando::Queda).or(n("end").map(Cuando::Acaba))?;
        let vuelta = v["round"].as_i64().unwrap_or(0);
        Some(Self { id: s("id"), rotulo: s("label"), total: n("total")?, cuando, fase: s("phase"), vuelta })
    }

    fn json(&self) -> Value {
        let mut v = json!({"id": self.id, "label": self.rotulo, "total": self.total as i64, "phase": self.fase, "round": self.vuelta});
        match self.cuando {
            Cuando::Acaba(t) => v["end"] = (t as i64).into(),
            Cuando::Queda(t) => v["left"] = (t as i64).into(),
        }
        v
    }

    fn queda(&self, ya: f64) -> f64 {
        match self.cuando {
            Cuando::Acaba(t) => (t - ya).max(0.0),
            Cuando::Queda(t) => t,
        }
    }

    fn parado(&self) -> bool {
        matches!(self.cuando, Cuando::Queda(_))
    }

    /// Con esa duración, y con el mismo tiempo por delante si sigue parado.
    fn con(&self, queda: f64, ya: f64, parado: bool) -> Self {
        let cuando = if parado { Cuando::Queda(queda) } else { Cuando::Acaba(ya + queda) };
        Self { cuando, total: self.total.max(queda), ..self.clone() }
    }

    /// Lo que dice al acabar, y el que le sigue si es un pomodoro.
    fn suena(&self, ya: f64) -> (Value, Option<Self>) {
        let (trabajo, descanso) = (self.fase == "work", self.fase == "rest");
        let largo = trabajo && self.vuelta % 4 == 0;
        let (icono, texto, debajo) = match () {
            _ if largo => ('\u{f0176}', "¡A descansar!", "15 minutos, te los ganaste".to_owned()),
            _ if trabajo => ('\u{f0176}', "¡A descansar!", format!("5 minutos  ·  pomodoro {}", self.vuelta)),
            _ if descanso => ('\u{f09d1}', "¡A concentrarse!", format!("Pomodoro {}", self.vuelta + 1)),
            _ if self.rotulo.is_empty() => ('\u{f009e}', "¡Tiempo!", palabras(self.total)),
            _ => ('\u{f009e}', "¡Tiempo!", self.rotulo.clone()),
        };
        let aviso = json!({"id": "timer", "source": "timer", "style": "timer", "icon": icono, "text": texto, "subtitle": debajo, "timeout": 7000});
        let otro = |minutos: f64, rotulo: &str, fase: &str, vuelta| Self {
            id: format!("{ya:.0}-{fase}"),
            rotulo: rotulo.into(),
            total: minutos * MINUTO,
            cuando: Cuando::Acaba(ya + minutos * MINUTO),
            fase: fase.into(),
            vuelta,
        };
        let sigue = match () {
            _ if trabajo => Some(otro(if largo { 15.0 } else { 5.0 }, "Descanso", "rest", self.vuelta)),
            _ if descanso => Some(otro(25.0, "Concentración", "work", self.vuelta + 1)),
            _ => None,
        };
        (aviso, sigue)
    }
}

pub fn archivo() -> PathBuf {
    crate::saber::cache().join(ARCHIVO)
}

/// Lo que falta, como en un reloj.
fn reloj(ms: f64) -> String {
    let s = (ms / 1000.0).ceil().max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn palabras(ms: f64) -> String {
    let s = (ms / 1000.0).round() as u64;
    let partes = [(s / 3600, "h"), (s / 60 % 60, "min"), (s % 60, "s")];
    let v: Vec<String> = partes.iter().filter(|p| p.0 > 0).map(|(n, que)| format!("{n} {que}")).collect();
    if v.is_empty() { "0 s".into() } else { v.join(" ") }
}

fn tamano(bytes: f64) -> String {
    let (mut n, mut u) = (bytes, 0);
    while n >= 1000.0 && u < 3 {
        n /= 1000.0;
        u += 1;
    }
    let s = if u == 0 || n >= 100.0 { format!("{n:.0}") } else { format!("{n:.1}").replace('.', ",") };
    format!("{s} {}", ["B", "KB", "MB", "GB"][u])
}

impl Trabajos {
    pub fn leer(&mut self) {
        let s = std::fs::read_to_string(archivo()).unwrap_or_default();
        self.temporizadores(&serde_json::from_str(&s).unwrap_or_default());
    }

    fn temporizadores(&mut self, v: &Value) {
        self.temporizadores = v.as_array().into_iter().flatten().filter_map(Tempo::leer).collect();
    }

    pub fn grabacion(&mut self, v: &Value) {
        self.graba = v["pid"].as_i64().map(|p| (p as i32, v["since"].as_f64().unwrap_or(0.0)));
    }

    pub fn descargas(&mut self, v: Value) {
        self.descargas = v.as_array().cloned().unwrap_or_default();
    }

    /// Lo que cuenta Quickshell: de eso solo vale lo que no se sabe aquí.
    pub fn de_quickshell(&mut self, v: &Value) {
        let suyo = |r: &&Value| matches!(r["kind"].as_str(), Some("updates" | "power"));
        self.de_el = v.as_array().into_iter().flatten().filter(suyo).cloned().collect();
    }

    /// Lo que se ve, con la forma en la que lo pintan el chip y la tarjeta.
    pub fn filas(&self, ya: f64) -> Value {
        let mut v = Vec::new();
        if let Some((_, desde)) = self.graba {
            v.push(json!({"kind": "recorder", "key": "rec", "glyph": '\u{f044a}', "title": "Grabando la pantalla",
                "detail": reloj(((ya - desde) / 1000.0).floor() * 1000.0), "frac": -1, "tone": "error"}));
        }
        // El color del chip lo pone el primero en acabar.
        let tono = match self.temporizadores.first() {
            Some(t) if !t.parado() && t.queda(ya) <= ACABA => "error",
            Some(t) if t.fase == "rest" => "good",
            _ => "accent",
        };
        for (i, t) in self.temporizadores.iter().enumerate() {
            let dibujo = match t.fase.as_str() {
                "rest" => '\u{f0176}',
                "work" => '\u{f09d1}',
                _ => '\u{f051b}',
            };
            let titulo =
                if t.rotulo.is_empty() { format!("Temporizador de {}", palabras(t.total)) } else { t.rotulo.clone() };
            v.push(json!({"kind": "timer", "key": t.id, "glyph": dibujo, "first": i == 0, "title": titulo, "paused": t.parado(),
                "detail": reloj(t.queda(ya)), "frac": (t.queda(ya) / t.total).min(1.0), "tone": tono}));
        }
        for d in &self.descargas {
            let n = |k: &str| d[k].as_f64().unwrap_or(0.0);
            let va = match () {
                _ if d["still"] == true => "  ·  parada".into(),
                _ if n("speed") > 0.0 => format!("  ·  {}/s", tamano(n("speed"))),
                _ => String::new(),
            };
            v.push(json!({"kind": "download", "key": d["key"], "glyph": '\u{f01da}', "title": d["name"], "frac": -1,
                "detail": tamano(n("bytes")) + &va, "tone": "accent"}));
        }
        if let Some((van, son)) = self.instala {
            let (detalle, parte) = match van {
                0 => ("En la terminal".into(), -1.0),
                _ => (format!("{van} de {}", son.max(van)), van as f64 / son.max(van) as f64),
            };
            v.push(json!({"kind": "updates", "key": "upd", "glyph": '\u{f03d5}', "title": "Actualizando el sistema",
                "detail": detalle, "frac": parte, "tone": "accent"}));
        }
        v.extend(self.de_el.iter().filter(|r| self.instala.is_none() || r["kind"] != "updates").cloned());
        if v.is_empty() { Value::Null } else { v.into() }
    }

    /// Los milisegundos hasta que cambie algún número. `sin_el`: también los que ya han acabado, que hay que quitarlos.
    pub fn proximo(&self, ya: f64, sin_el: bool) -> Option<f64> {
        let graba = self.graba.map(|g| 1000.0 - (ya - g.1).rem_euclid(1000.0));
        let quedan = self
            .temporizadores
            .iter()
            .filter(|t| !t.parado() && (sin_el || t.queda(ya) > 0.0))
            .map(|t| t.queda(ya) % 1000.0);
        quedan.chain(graba).map(|ms| ms + 2.0).reduce(f64::min)
    }

    fn guardar(&mut self, ya: f64) {
        self.temporizadores.sort_by(|a, b| a.queda(ya).total_cmp(&b.queda(ya)));
        let v: Value = self.temporizadores.iter().map(Tempo::json).collect();
        escribir(&archivo(), &format!("{v}\n"));
    }

    /// Los que han acabado: lo que hay que decir de cada uno, y si era de un pomodoro.
    pub fn acaban(&mut self, ya: f64) -> Vec<(Value, bool)> {
        let acabado = |t: &mut Tempo| !t.parado() && t.queda(ya) <= 0.0;
        let v: Vec<Tempo> = self.temporizadores.extract_if(.., acabado).collect();
        if v.is_empty() {
            return Vec::new();
        }
        let dichos = v.iter().map(|t| {
            let (aviso, sigue) = t.suena(ya);
            self.temporizadores.extend(sigue);
            (aviso, !t.fase.is_empty())
        });
        let dichos = dichos.collect();
        self.guardar(ya);
        dichos
    }

    /// Lo que se hace con el primero, o con el de esa clave si se quita. Solo sin Quickshell.
    pub fn tocar(&mut self, que: &str, clave: &str, minutos: f64, ya: f64) {
        let Some(t) = self.temporizadores.first() else { return };
        match que {
            "job" => self.temporizadores[0] = t.con(t.queda(ya).max(1000.0), ya, !t.parado()),
            "jobWheel" => {
                let queda = (t.queda(ya) + minutos * MINUTO).clamp(1000.0, DIA);
                self.temporizadores[0] = t.con(queda, ya, t.parado());
            }
            "jobCancel" => _ = self.temporizadores.remove(0),
            "jobDrop" => self.temporizadores.retain(|t| t.id != clave),
            _ => return,
        }
        self.guardar(ya);
    }

    /// Uno nuevo, sin Quickshell. El pomodoro va solo: trabajo y descanso hasta que se cancele.
    pub fn poner(&mut self, ms: f64, rotulo: &str, pomodoro: bool, ya: f64) {
        if pomodoro {
            self.temporizadores.retain(|t| t.fase.is_empty());
        }
        self.temporizadores.push(Tempo {
            id: format!("{ya:.0}-{}", self.temporizadores.len()),
            rotulo: rotulo.into(),
            total: ms,
            cuando: Cuando::Acaba(ya + ms),
            fase: if pomodoro { "work".into() } else { String::new() },
            vuelta: pomodoro as i64,
        });
        let queda = |t: &Tempo| t.queda(ya);
        self.temporizadores.sort_by(|a, b| queda(a).total_cmp(&queda(b)));
        let v: Vec<Value> = self.temporizadores.iter().map(Tempo::json).collect();
        escribir(&archivo(), &format!("{}\n", Value::from(v)));
    }

    pub fn parar_de_grabar(&self) {
        if let Some((pid, _)) = self.graba {
            // SAFETY: llamada sin punteros. Con esta señal cierra bien el archivo.
            unsafe { libc::kill(pid, libc::SIGINT) };
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn con(v: Value) -> Trabajos {
        let mut t = Trabajos::default();
        t.temporizadores(&v);
        t
    }

    #[test]
    fn dice_lo_que_hay_en_marcha() {
        let mut t = con(json!([{"id": "a", "label": "", "total": 600_000, "end": 372_300, "phase": "", "round": 0},
            {"id": "b", "label": "Té", "total": 60_000, "left": 30_000}, {"id": "malo"}]));
        t.grabacion(&json!({"pid": 5, "since": 0}));
        t.descargas(json!([{"key": "x.part", "name": "x", "bytes": 1_234_567, "speed": 8_400_000, "still": false}]));
        let f = t.filas(1500.0);
        let d: Vec<_> = f.as_array().unwrap().iter().map(|r| r["detail"].as_str().unwrap()).collect();
        assert_eq!(d, ["0:01", "6:11", "0:30", "1,2 MB  ·  8,4 MB/s"]);
        assert_eq!((&f[1]["title"], &f[2]["paused"]), (&json!("Temporizador de 10 min"), &json!(true)));
        // Lo próximo que cambia es el segundo de la grabación.
        assert_eq!(t.proximo(1500.0, false), Some(502.0));
        t.grabacion(&Value::Null);
        assert_eq!((t.proximo(372_300.0, false), t.proximo(372_300.0, true)), (None, Some(2.0)));
        assert!(Trabajos::default().filas(0.0).is_null() && Trabajos::default().proximo(0.0, true).is_none());
    }

    #[test]
    fn se_paran_y_se_alargan() {
        let mut t = con(json!([{"id": "a", "total": 60_000, "end": 61_000}]));
        t.tocar("job", "", 0.0, 1000.0);
        assert_eq!(t.temporizadores[0].cuando, Cuando::Queda(60_000.0));
        t.tocar("jobWheel", "", 1.0, 5000.0);
        assert_eq!((t.temporizadores[0].queda(9e9), t.temporizadores[0].total), (120_000.0, 120_000.0));
        t.tocar("job", "", 0.0, 10_000.0);
        assert_eq!(t.temporizadores[0].cuando, Cuando::Acaba(130_000.0));
        t.tocar("jobDrop", "otro", 0.0, 0.0);
        assert_eq!(t.temporizadores.len(), 1);
        t.tocar("jobCancel", "", 0.0, 0.0);
        assert!(t.temporizadores.is_empty());
    }

    #[test]
    fn el_pomodoro_sigue_solo() {
        let mut t = con(json!([{"id": "a", "total": 1000, "end": 1000, "phase": "work", "round": 4},
            {"id": "b", "label": "Té", "total": 1000, "end": 900}, {"id": "c", "total": 5, "left": 5}]));
        let v = t.acaban(1000.0);
        assert_eq!((v.len(), v[0].1, v[1].1), (2, true, false));
        assert_eq!(v[1].0["subtitle"], "Té");
        assert_eq!(t.temporizadores.iter().map(|t| t.fase.as_str()).collect::<Vec<_>>(), ["", "rest"]);
        assert_eq!(t.temporizadores[1].total, 15.0 * MINUTO); // a la cuarta, descanso largo
        assert!(t.acaban(1001.0).is_empty());
        assert_eq!(Tempo::leer(&t.temporizadores[1].json()).as_ref(), Some(&t.temporizadores[1]));
    }

    #[test]
    fn de_quickshell_solo_lo_que_no_se_sabe_aqui() {
        let mut t = Trabajos::default();
        t.de_quickshell(&json!([{"kind": "timer"}, {"kind": "power"}, {"kind": "updates"}]));
        assert_eq!(t.filas(0.0).as_array().map(Vec::len), Some(2));
        t.instala = Some((3, 12));
        let f = t.filas(0.0);
        assert_eq!((f.as_array().map(Vec::len), &f[0]["detail"]), (Some(2), &json!("3 de 12")));
    }
}
