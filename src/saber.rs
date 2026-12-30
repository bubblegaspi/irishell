//! Lo que la barra enseña y no es de Hyprland: el sonido, las baterías, el procesador, los trabajos, Claude… Casi todo lo
//! cuenta [`watchles`](https://github.com/bubblegaspi/watchles), que se arranca aquí y avisa de lo que cambia; lo demás está en archivos.

use crate::escritorio::{Escritorio, Ventana};
use crate::gl;
use crate::novedades::{self, Novedades};
use crate::plan::{CINCO, Limite, SEMANA};
use crate::reloj::ms;
use crate::reproductor::Reproductores;
use crate::trabajos::{self, Trabajos};
use calloop::channel::Sender;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

const DEL_PLAN: &str = "osd-claude-usage.json";
/// Los archivos de `cache()` que interesan.
pub const ARCHIVOS: [&str; 3] = [DEL_PLAN, trabajos::ARCHIVO, novedades::ARCHIVO];
/// Lo que vale lo último que se ha pedido de volumen: con la rueda deprisa, lo que se sabe va por detrás.
const PEDIDO: f64 = 0.4;
/// Al 100 % hay un tope: solo lo pasa un paso dado tras una pausa, para que nadie se lleve un susto.
const DESCANSO: f64 = 0.7;

pub fn casa() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

pub fn cache() -> PathBuf {
    casa().join(".cache")
}

/// Lo que llega de otros hilos.
pub enum Noticia {
    /// Una línea de `watchles`: de qué es, y cómo está.
    Dice(String, String),
    /// Un aviso de `watchles`.
    Avisa(Value),
    /// Los temas que hay, para pasar al siguiente.
    Temas(Value),
    /// Los paquetes que se han puesto; `None` es que se ha cerrado la terminal.
    Instala(Option<u32>),
}

/// Cómo tiene que ir `watchles`.
#[derive(Default)]
struct Marcha {
    /// También da los avisos.
    avisos: bool,
    /// El que está en marcha.
    pid: Option<i32>,
}

/// Lo que cuenta `watchles` de cómo está todo; lo demás que dice son avisos.
const DATOS: [&str; 12] =
    ["sys", "gpu", "caps", "sessions", "sound", "bt", "mouse", "keyboard", "recorder", "halves", "-", "+"];

/// Una línea suya. Un aviso lleva de quién es, que de eso dependen el tamaño y el sitio.
fn entender(l: &str) -> Option<Noticia> {
    let (que, datos) = l.split_once(' ').unwrap_or((l, ""));
    if DATOS.contains(&que) {
        return Some(Noticia::Dice(que.to_owned(), datos.to_owned()));
    }
    let mut v = de_json(datos);
    v.as_object_mut()?.insert("source".into(), que.into());
    if v["edit"].is_string() {
        v["subtitle"] = "Clic para abrirla".into(); // el editor es de Quickshell
    }
    Some(Noticia::Avisa(v))
}

#[derive(Default)]
struct Volumen {
    pedido: f64,
    en: f64,
}

pub struct Saber {
    sonido: Value,
    bluetooth: Value,
    raton: Value,
    teclado: String,
    sesiones: Vec<Value>,
    /// Las que han acabado y no se han mirado, por su proceso.
    acabadas: HashSet<i64>,
    plan: Value,
    pub trabajos: Trabajos,
    pub novedades: Novedades,
    pub suenan: Reproductores,
    volumen: Volumen,
    /// Quien habla con el sonido.
    pide: mpsc::Sender<Vec<String>>,
    pub manda: Sender<Noticia>,
    marcha: Arc<Mutex<Marcha>>,
    /// De los límites que ya se ha avisado, cuándo se renuevan.
    dichos: [f64; 2],
}

/// Un programa que puede estar en `~/.local/bin`, que no siempre está en el PATH de la sesión.
pub fn programa(nombre: &str) -> PathBuf {
    let suyo = casa().join(".local/bin").join(nombre);
    if suyo.exists() { suyo } else { nombre.into() }
}

/// Una carpeta del usuario («DOWNLOAD»), como la diga `user-dirs.dirs`; si no dice nada, `si_no` en casa.
pub fn carpeta_de(cual: &str, si_no: &str) -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| casa().join(".config"), PathBuf::from);
    let texto = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    de_user_dirs(&texto, cual, &casa()).unwrap_or_else(|| casa().join(si_no))
}

/// La línea `XDG_<cual>_DIR="$HOME/…"`. Solo valen las rutas enteras, y la casa sola quiere decir que no hay.
fn de_user_dirs(texto: &str, cual: &str, casa: &Path) -> Option<PathBuf> {
    let clave = format!("XDG_{cual}_DIR=");
    let valor = texto.lines().rev().find_map(|l| l.trim().strip_prefix(&clave))?.trim_matches('"');
    let ruta = match valor.strip_prefix("$HOME") {
        Some(resto) => casa.join(resto.trim_start_matches('/')),
        None => PathBuf::from(valor),
    };
    (ruta.is_absolute() && ruta != casa).then_some(ruta)
}

/// Arranca `watchles` y cuenta lo que dice. Si se cae vuelve a empezar, cada vez con más calma.
fn escuchar(manda: Sender<Noticia>, marcha: Arc<Mutex<Marcha>>) {
    let programa = programa("watchles");
    let mut espera = 1;
    loop {
        let desde = Instant::now();
        let mut orden = Command::new(&programa);
        gl::sin_heredar(&mut orden).arg("--barra").stdin(Stdio::null()).stdout(Stdio::piped());
        let mut m = marcha.lock().unwrap_or_else(PoisonError::into_inner);
        let avisos = m.avisos;
        if avisos {
            orden.arg("--avisos");
        }
        let nuevo = orden.spawn();
        m.pid = nuevo.as_ref().ok().map(|h| h.id() as i32);
        drop(m);
        match nuevo {
            Ok(mut h) => {
                for l in h.stdout.take().into_iter().flat_map(|s| BufReader::new(s).lines()).map_while(Result::ok) {
                    if l.starts_with("- ") && !l.contains(" done ") {
                        eprintln!("irishell: watchles: {}", &l[2..]);
                    }
                    if entender(&l).is_some_and(|n| manda.send(n).is_err()) {
                        return;
                    }
                }
                // Antes de recogerlo: después, su número puede ser de otro.
                marcha.lock().unwrap_or_else(PoisonError::into_inner).pid = None;
                _ = h.wait();
            }
            Err(e) => {
                eprintln!("irishell: {}: {e}", programa.display());
                // Sin él no hay nada que esperar: la barra se queda sin sus datos.
                if e.kind() == std::io::ErrorKind::NotFound {
                    return;
                }
            }
        }
        if marcha.lock().unwrap_or_else(PoisonError::into_inner).avisos != avisos {
            continue; // se ha parado aquí, para que vaya de la otra manera
        }
        espera = if desde.elapsed() > Duration::from_secs(60) { 1 } else { (espera * 2).min(30) };
        std::thread::sleep(Duration::from_secs(espera));
    }
}

/// De uno en uno, y de varios volúmenes seguidos, solo el último.
fn al_sonido(recibe: mpsc::Receiver<Vec<String>>) {
    while let Ok(primera) = recibe.recv() {
        let mut v = vec![primera];
        for o in recibe.try_iter() {
            if o[0] == "set-sink-volume" && v.last().is_some_and(|u| u[..2] == o[..2]) {
                v.pop();
            }
            v.push(o);
        }
        for o in v {
            if let Err(e) = Command::new("pactl").args(o).stdin(Stdio::null()).stdout(Stdio::null()).status() {
                eprintln!("irishell: pactl: {e}");
            }
        }
    }
}

fn de_json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_default()
}

/// `cpu=3 mem=6.1 ip=…`. La memoria y la dirección se enseñan como vienen.
fn numeros(s: &str) -> Value {
    let uno = |p: &str| {
        let (k, v) = p.split_once('=')?;
        let n = v.parse::<f64>().ok().filter(|_| k != "mem" && k != "ip");
        Some((k.to_owned(), n.map_or_else(|| v.into(), |n| Value::from(n as i64))))
    };
    Value::Object(s.split(' ').filter_map(uno).collect())
}

/// El dibujo de un aparato, por como lo llama BlueZ.
fn dibujo(icono: &str) -> char {
    const DE: [(&str, char); 12] = [
        ("headphone", '\u{f02cb}'),
        ("headset", '\u{f02ce}'),
        ("speaker", '\u{f04c3}'),
        ("audio-card", '\u{f04c3}'),
        ("mouse", '\u{f037d}'),
        ("keyboard", '\u{f030c}'),
        ("gaming", '\u{f02b4}'),
        ("tablet", '\u{f04f6}'),
        ("phone", '\u{f011c}'),
        ("computer", '\u{f0322}'),
        ("camera", '\u{f0100}'),
        ("printer", '\u{f042a}'),
    ];
    let i = icono.to_lowercase();
    DE.iter().find(|d| i.contains(d.0)).map_or('\u{f00af}', |d| d.1)
}

impl Saber {
    pub fn nuevo(manda: Sender<Noticia>) -> Self {
        let (pide, recibe) = mpsc::channel();
        std::thread::spawn(move || al_sonido(recibe));
        let mut s = Self::vacio(manda, pide);
        let (suya, marcha) = (s.manda.clone(), s.marcha.clone());
        std::thread::spawn(move || escuchar(suya, marcha));
        ARCHIVOS.iter().for_each(|a| _ = s.releer(a));
        s
    }

    fn vacio(manda: Sender<Noticia>, pide: mpsc::Sender<Vec<String>>) -> Self {
        Self {
            sonido: Value::Null,
            bluetooth: Value::Null,
            raton: Value::Null,
            teclado: String::new(),
            sesiones: Vec::new(),
            acabadas: HashSet::new(),
            plan: Value::Null,
            trabajos: Trabajos::default(),
            novedades: Novedades::nuevas(),
            suenan: Reproductores::default(),
            volumen: Volumen::default(),
            pide,
            manda,
            marcha: Arc::default(),
            dichos: [0.0; 2],
        }
    }

    /// Que `watchles` dé también los avisos, o que deje de darlos.
    pub fn avisar(&self, si: bool) {
        let mut m = self.marcha.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::replace(&mut m.avisos, si) != si
            && let Some(pid) = m.pid
        {
            // SAFETY: el proceso es suyo y, con el candado cogido, aún no se ha recogido.
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }

    /// Los límites de Claude que acaban de llegar al 90 %, cada uno una vez.
    fn casi_acabados(&mut self, antes: &Value, ya: f64) -> Vec<Value> {
        const DIBUJO: [&str; 7] = [
            "..XXXXXXXX..",
            "..XXXXXXXX..",
            "..XeXXXXeX..",
            "XXXeXXXXeXXX",
            "XXXXXXXXXXXX",
            "..XXXXXXXX..",
            "..X.X..X.X..",
        ];
        let mut v = Vec::new();
        let cuales = [("five_hour", CINCO, "las 5 horas"), ("seven_day", SEMANA, "la semana")];
        for (i, (k, dura, nombre)) in cuales.into_iter().enumerate() {
            let Some(l) = self.limite(k, dura, ya).filter(|l| l.usado >= 90.0) else { continue };
            let estaba = antes[k]["used"].as_f64().is_some_and(|u| u >= 90.0) && antes[k]["reset"] == l.acaba;
            if antes.is_null() || estaba || self.dichos[i] == l.acaba {
                continue;
            }
            self.dichos[i] = l.acaba;
            let lleno = l.usado >= 100.0;
            let que =
                if lleno { format!("Límite de {nombre} alcanzado") } else { format!("{:.0} % de {nombre}", l.usado) };
            v.push(
                json!({"id": "claude-limit", "source": "claude", "style": "claude", "ask": !lleno, "pixels": DIBUJO,
                "pixelColor": "#D97757", "timeout": 5000, "text": que,
                "subtitle": format!("Se renueva {}", l.cuando(ya / 1000.0))}),
            );
        }
        v
    }

    /// Ese archivo ha cambiado. Devuelve los avisos que toca dar por eso.
    pub fn releer(&mut self, archivo: &str) -> Vec<Value> {
        match archivo {
            DEL_PLAN => {
                if let Ok(s) = std::fs::read_to_string(cache().join(DEL_PLAN)) {
                    let antes = std::mem::replace(&mut self.plan, de_json(&s));
                    return self.casi_acabados(&antes, ms());
                }
            }
            trabajos::ARCHIVO => self.trabajos.leer(),
            novedades::ARCHIVO => self.novedades.leer(),
            _ => {}
        }
        Vec::new()
    }

    /// Lo que dice `watchles`. Lo que se enseña tal cual se devuelve; lo demás se guarda para `cosas`.
    pub fn dice(&mut self, que: &str, datos: &str, e: &Escritorio) -> Option<(&'static str, Value)> {
        match que {
            "sys" => return Some(("sys", numeros(datos))),
            "gpu" => return Some(("gpu", numeros(datos))),
            "caps" => return Some(("caps", (datos == "1").into())),
            "sound" => self.sonido = de_json(datos),
            "bt" => self.bluetooth = de_json(datos),
            "mouse" => self.raton = de_json(datos),
            "keyboard" => self.teclado = datos.to_owned(),
            "recorder" => self.trabajos.grabacion(&de_json(datos)),
            "halves" => self.trabajos.descargas(de_json(datos)),
            "sessions" => {
                let nuevas = de_json(datos)["sessions"].as_array().cloned().unwrap_or_default();
                self.poner_sesiones(nuevas, e);
            }
            "-" if datos.starts_with("sessions ") => self.poner_sesiones(Vec::new(), e),
            _ => {}
        }
        None
    }

    /// Todo lo demás de lo que se enseña.
    pub fn cosas(&self) -> Vec<(&'static str, Value)> {
        let mut v = vec![
            ("battery", self.baterias()),
            ("jobs", self.trabajos.filas(ms())),
            ("claude", self.claude(ms())),
            ("updates", self.novedades.valor(self.trabajos.instala.is_some())),
            ("media", self.suenan.valor()),
        ];
        if self.sonido.is_null() {
            return v; // aún no se sabe
        }
        let s = &self.sonido["sink"];
        if s.is_object() {
            let id = s["id"].as_str().unwrap_or("");
            let suya = |a: &&Value| a["mac"].as_str().is_some_and(|m| id.contains(&m.replace(':', "_")));
            let carga =
                self.bluetooth.as_array().into_iter().flatten().find(suya).map_or(json!(-1), |a| a["level"].clone());
            v.push((
                "volume",
                json!({"volume": s["volume"], "muted": s["muted"], "name": s["name"], "battery": carga}),
            ));
        }
        let m = &self.sonido["mic"];
        let micro = json!({"muted": m["muted"], "used": m["used"], "name": m["name"]});
        v.push(("mic", if m.is_object() { micro } else { Value::Null }));
        v
    }

    fn baterias(&self) -> Value {
        let mut v = Vec::new();
        for a in self.bluetooth.as_array().into_iter().flatten() {
            let glifo = dibujo(a["icon"].as_str().unwrap_or(""));
            v.push(json!({"glyph": glifo, "name": a["name"], "level": a["level"], "charging": false}));
        }
        if self.raton.is_object() {
            v.push(json!({"glyph": '\u{f037d}', "name": "Mouse ATK", "level": self.raton["level"], "charging": self.raton["charging"]}));
        }
        if !self.teclado.is_empty() {
            let perdido = self.teclado == "perdido";
            let nota = match self.teclado.as_str() {
                "perdido" => "Sin señal (apagado o dormido)",
                "cable" => "Por cable",
                _ => "Por 2.4G",
            };
            v.push(
                json!({"glyph": if perdido { '\u{f0e4b}' } else { '\u{f030c}' }, "name": "Teclado AJAZZ", "level": -1,
                "charging": false, "lost": perdido, "note": nota}),
            );
        }
        if v.is_empty() { Value::Null } else { v.into() }
    }

    // ---- Claude

    fn poner_sesiones(&mut self, nuevas: Vec<Value>, e: &Escritorio) {
        let acaba = |s: &Value| {
            let pid = s["pid"].as_i64()?;
            let trabajaba = self.sesiones.iter().any(|a| a["pid"] == s["pid"] && a["state"] != "idle");
            let si = s["state"] == "idle" && (trabajaba || self.acabadas.contains(&pid)) && !mirando(s, e);
            si.then_some(pid)
        };
        self.acabadas = nuevas.iter().filter_map(acaba).collect();
        self.sesiones = nuevas;
    }

    /// Las que se están viendo ya no hace falta decirlas. Devuelve si ha cambiado algo.
    pub fn mirar(&mut self, e: &Escritorio) -> bool {
        if self.acabadas.is_empty() {
            return false;
        }
        let vistas: Vec<i64> =
            self.sesiones.iter().filter(|s| mirando(s, e)).filter_map(|s| s["pid"].as_i64()).collect();
        let antes = self.acabadas.len();
        self.acabadas.retain(|p| !vistas.contains(p));
        antes != self.acabadas.len()
    }

    fn como(&self, s: &Value) -> &'static str {
        let acabada = s["pid"].as_i64().is_some_and(|p| self.acabadas.contains(&p));
        match s["state"].as_str() {
            Some("waiting") => "waiting",
            Some("busy") => "busy",
            _ if acabada => "done",
            _ => "idle",
        }
    }

    /// La que más interesa: la que espera, la que trabaja, la que ha acabado; y de esas, la última.
    fn primera(&self) -> Option<&Value> {
        let orden = |s: &Value| ["waiting", "busy", "done", "idle"].iter().position(|c| *c == self.como(s));
        let desde = |s: &Value| s["since"].as_f64().unwrap_or(0.0);
        self.sesiones.iter().min_by(|a, b| orden(a).cmp(&orden(b)).then(desde(b).total_cmp(&desde(a))))
    }

    fn limite(&self, cual: &str, dura: f64, ya: f64) -> Option<Limite> {
        Limite::leer(&self.plan[cual], dura, ya / 1000.0)
    }

    fn claude(&self, ya: f64) -> Value {
        let Some(s) = self.primera() else { return Value::Null };
        let (cinco, semana) = (self.limite("five_hour", CINCO, ya), self.limite("seven_day", SEMANA, ya));
        // El que se va a acabar antes.
        let usado =
            cinco.map_or(-1.0, |l| l.usado).max(semana.map_or(-1.0, |l| if l.usado >= 80.0 { l.usado } else { -1.0 }));
        let di = |l: Option<Limite>| l.map(|l| json!({"used": l.usado, "reset": l.acaba}));
        let todas: Value = self.sesiones.iter().map(|s| json!({"state": self.como(s), "name": s["name"]})).collect();
        json!({"state": self.como(s), "since": s["since"], "used": usado, "count": self.sesiones.len(),
            "five": di(cinco), "week": di(semana), "sessions": todas})
    }

    /// La ventana de la que más interesa, que con esto ya se ha mirado.
    pub fn visitar(&mut self, e: &Escritorio) -> Option<u64> {
        let s = self.primera()?;
        let (pid, suya) = (s["pid"].as_i64(), ventana(s, e).map(|v| v.direccion));
        pid.map(|p| self.acabadas.remove(&p));
        suya
    }

    // ---- lo que se pide

    /// Lo del sonido. `false` si no era de eso.
    pub fn hacer(&mut self, que: &Value, ahora: f64) -> bool {
        let (salida, micro) = (&self.sonido["sink"], &self.sonido["mic"]);
        let id = |v: &Value| v["id"].as_str().unwrap_or("").to_owned();
        let orden = match que["do"].as_str() {
            Some("volume") => {
                let sabido = salida["volume"].as_f64().unwrap_or(0.0);
                let v = if ahora < self.volumen.en + PEDIDO { self.volumen.pedido } else { sabido };
                let descansado = ahora >= self.volumen.en + DESCANSO;
                let v = subir(v, 0.01 * que["steps"].as_f64().unwrap_or(0.0), descansado);
                self.volumen = Volumen { pedido: v, en: ahora };
                ["set-sink-volume".into(), id(salida), format!("{:.0}%", v * 100.0)]
            }
            Some("mute") => ["set-sink-mute".into(), id(salida), "toggle".into()],
            Some("mic") => ["set-source-mute".into(), id(micro), "toggle".into()],
            _ => return false,
        };
        if !orden[1].is_empty() {
            _ = self.pide.send(orden.into());
        }
        true
    }

    /// Los milisegundos hasta que cambie algo solo. `sin_el`: lo que lleva Quickshell es cosa de aquí.
    pub fn proximo(&self, ya: f64, sin_el: bool) -> f64 {
        let renueva = [self.limite("five_hour", CINCO, ya), self.limite("seven_day", SEMANA, ya)];
        let renueva = renueva.into_iter().flatten().map(|l| l.acaba * 1000.0 - ya + 50.0);
        let toca = sin_el.then(|| (self.novedades.toca() - ya).max(0.0));
        renueva.chain(self.trabajos.proximo(ya, sin_el)).chain(toca).fold(f64::INFINITY, f64::min)
    }
}

/// Cuánto queda el volumen tras ese paso.
fn subir(v: f64, paso: f64, descansado: bool) -> f64 {
    let tope = if v > 1.004 || (v > 0.995 && descansado) { 2.0 } else { 1.0 };
    let v = if paso > 0.0 { (v + paso).min(tope).max(v) } else { v + paso };
    v.max(0.0)
}

/// La ventana de la terminal en la que está. Una misma puede tener varias: mejor la que lleva su nombre.
fn ventana<'a>(s: &Value, e: &'a Escritorio) -> Option<&'a Ventana> {
    let de = |v: &&Ventana| s["parents"].as_array().is_some_and(|p| p.iter().any(|p| p.as_i64() == Some(v.pid)));
    let nombre = s["name"].as_str().unwrap_or("");
    let suyas = || e.ventanas.iter().filter(de);
    suyas().find(|v| v.titulo.contains(nombre)).or_else(|| suyas().next())
}

fn mirando(s: &Value, e: &Escritorio) -> bool {
    ventana(s, e).is_some_and(|v| v.direccion == e.enfocada())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_carpetas_salen_de_user_dirs() {
        let casa = Path::new("/home/x");
        let texto = "XDG_DOWNLOAD_DIR=\"$HOME/Bajadas\"\nXDG_MUSIC_DIR=\"$HOME/\"\n";
        assert_eq!(de_user_dirs(texto, "DOWNLOAD", casa), Some("/home/x/Bajadas".into()));
        assert_eq!(de_user_dirs(texto, "MUSIC", casa), None);
    }

    fn saber() -> (Saber, mpsc::Receiver<Vec<String>>) {
        let (pide, recibe) = mpsc::channel();
        (Saber::vacio(calloop::channel::channel().0, pide), recibe)
    }

    fn escritorio(enfocada: &str) -> Escritorio {
        let mut e = Escritorio::default();
        let v =
            json!([{"address": "0x1", "pid": 7, "title": "zsh"}, {"address": "0x2", "pid": 7, "title": "✳ irishell"}]);
        e.leer(&[json!([]), json!([]), v]);
        e.suceso(&format!("activewindowv2>>{enfocada}"));
        e
    }

    fn cosa(s: &Saber, que: &str) -> Value {
        s.cosas().into_iter().find(|c| c.0 == que).map_or(json!("nada"), |c| c.1)
    }

    #[test]
    fn entiende_a_watchles() {
        let ((mut s, _), e) = (saber(), Escritorio::default());
        let (que, v) = s.dice("sys", "cpu=3 mem=6.1 ip=10.0.0.2/24 temp=48 rx=131 tx=0", &e).unwrap();
        assert_eq!((que, &v["cpu"], &v["mem"], &v["ip"]), ("sys", &json!(3), &json!("6.1"), &json!("10.0.0.2/24")));
        assert_eq!(cosa(&s, "volume"), "nada");
        s.dice(
            "sound",
            r#"{"sink":{"id":"bluez_output.41_42.1","name":"A","volume":0.5,"muted":false},"mic":null}"#,
            &e,
        );
        s.dice("bt", r#"[{"mac":"41:42","name":"A","level":0.7,"icon":"audio-headset"}]"#, &e);
        assert_eq!((&cosa(&s, "volume")["battery"], cosa(&s, "mic")), (&json!(0.7), Value::Null));
        s.dice("keyboard", "perdido", &e);
        let b = cosa(&s, "battery");
        assert_eq!(
            (b.as_array().map(Vec::len), &b[0]["glyph"], &b[1]["lost"]),
            (Some(2), &json!("\u{f02ce}"), &json!(true))
        );
        s.dice("keyboard", "", &e);
        s.dice("bt", "[]", &e);
        assert!(cosa(&s, "battery").is_null());
    }

    #[test]
    fn una_sesion_que_acaba_se_dice_hasta_que_se_mira() {
        let (mut s, _) = saber();
        let dice = |como: &str| {
            json!({"sessions": [{"pid": 9, "name": "irishell", "state": como, "since": 5, "parents": [9, 7]}]})
                .to_string()
        };
        let (fuera, dentro) = (escritorio("1"), escritorio("2"));
        s.dice("sessions", &dice("idle"), &fuera);
        assert_eq!(cosa(&s, "claude")["state"], "idle");
        s.dice("sessions", &dice("busy"), &fuera);
        s.dice("sessions", &dice("idle"), &fuera);
        assert_eq!(cosa(&s, "claude")["state"], "done");
        assert!(!s.mirar(&fuera) && s.mirar(&dentro));
        assert_eq!(cosa(&s, "claude")["state"], "idle");
        // Si acaba delante de quien mira, no hay nada que decir.
        s.dice("sessions", &dice("busy"), &dentro);
        s.dice("sessions", &dice("idle"), &dentro);
        assert_eq!(cosa(&s, "claude")["state"], "idle");
        assert_eq!(s.visitar(&fuera), Some(2)); // la que lleva su nombre
        s.dice("-", "sessions retry algo", &fuera);
        assert!(cosa(&s, "claude").is_null());
    }

    #[test]
    fn manda_la_que_espera_y_el_limite_que_se_acaba() {
        let (mut s, _) = saber();
        let una = |pid: i64, como: &str, desde: i64| json!({"pid": pid, "name": "x", "state": como, "since": desde});
        s.poner_sesiones(vec![una(1, "busy", 9), una(2, "waiting", 1), una(3, "waiting", 2)], &Escritorio::default());
        s.plan = json!({"five_hour": {"used": 40, "reset": 100}, "seven_day": {"used": 82, "reset": 1000}});
        let c = s.claude(50_000.0);
        assert_eq!((&c["since"], &c["used"], &c["count"]), (&json!(2), &json!(82.0), &json!(3)));
        assert!(s.claude(200_000.0)["five"].is_null());
        assert_eq!(s.proximo(50_000.0, false), 50_050.0);
    }

    #[test]
    fn un_limite_se_avisa_una_vez() {
        let (mut s, _) = saber();
        let plan = |u: i64, r: i64| json!({"five_hour": {"used": u, "reset": r}});
        let mut pasa = |antes: &Value, u, r| {
            s.plan = plan(u, r);
            s.casi_acabados(antes, 0.0).len()
        };
        assert_eq!(pasa(&Value::Null, 95, 100), 0); // acaba de empezar
        assert_eq!((pasa(&plan(80, 100), 91, 100), pasa(&plan(80, 100), 92, 100)), (1, 0));
        assert_eq!((pasa(&plan(92, 100), 95, 100), pasa(&plan(95, 100), 90, 200)), (0, 1)); // otro nuevo
    }

    #[test]
    fn distingue_los_avisos_de_los_datos() {
        assert!(matches!(entender("sound {}"), Some(Noticia::Dice(q, d)) if q == "sound" && d == "{}"));
        let Some(Noticia::Avisa(v)) = entender(r#"volume {"text":"Volumen"}"#) else { panic!() };
        assert_eq!((&v["source"], &v["text"]), (&json!("volume"), &json!("Volumen")));
        assert!(entender("volume roto").is_none());
    }

    #[test]
    fn el_volumen_para_en_el_cien() {
        assert_eq!((subir(0.99, 0.05, false), subir(1.0, 0.05, false)), (1.0, 1.0));
        assert_eq!((subir(1.0, 0.05, true), subir(1.5, 0.9, false), subir(0.01, -0.05, true)), (1.05, 2.0, 0.0));
        let (mut s, pide) = saber();
        s.dice("sound", r#"{"sink":{"id":"a","volume":0.5},"mic":{"id":"b"}}"#, &Escritorio::default());
        for ahora in [10.0, 10.1] {
            assert!(s.hacer(&json!({"do": "volume", "steps": 2}), ahora));
        }
        assert!(s.hacer(&json!({"do": "mic"}), 11.0) && !s.hacer(&json!({"do": "panel"}), 11.0));
        let v: Vec<String> = pide.try_iter().map(|o| o.join(" ")).collect();
        assert_eq!(v, ["set-sink-volume a 52%", "set-sink-volume a 54%", "set-source-mute b toggle"]);
    }
}
