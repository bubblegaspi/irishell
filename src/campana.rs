//! Lo que guarda la campana: las notificaciones que han llegado, cuántas quedan por leer, si no hay que molestar y las que
//! vuelven más tarde. Los archivos son los mismos de Quickshell, que los lee para la pantalla de bloqueo y los sigue
//! llevando él cuando esta shell no está en marcha.

use crate::hypr::carpeta;
use crate::nota::Nota;
use crate::reloj::{self, ms};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const TOPE: usize = 100;
const DIAS: f64 = 30.0;
/// Lo que se espera antes de escribir el archivo, por si llegan más.
const POSO: f64 = 0.4;
/// Lo que se puede deshacer lo último que se ha quitado.
const DESHACER: f64 = 7.0;
/// El reloj del equipo puede dar un salto (al volver de estar suspendido): no se duerme más que esto.
const SIESTA: f64 = 600.0;

pub struct Guardada {
    /// Para reconocerla.
    pub serie: u64,
    pub nota: Nota,
    /// Cuándo llegó, en milisegundos desde 1970.
    pub ts: f64,
    /// La ha recibido esta shell y no se ha reiniciado: si la app la cambia, es esta.
    viva: bool,
}

/// Lo último que se ha quitado.
struct Ida {
    entradas: Vec<Guardada>,
    texto: String,
    /// Si se han dejado para más tarde, para cuándo.
    luego: Option<f64>,
    hasta: f64,
}

/// A qué horas no molestar, en minutos desde medianoche. Puede cruzarla.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
struct Horario {
    puesto: bool,
    de: i64,
    a: i64,
}

impl Horario {
    fn dentro(&self, m: i64) -> bool {
        if self.de <= self.a { (self.de..self.a).contains(&m) } else { m >= self.de || m < self.a }
    }
}

#[derive(Default)]
pub struct Campana {
    /// La más nueva, la primera.
    pub guardadas: Vec<Guardada>,
    pub sin_leer: usize,
    serie: u64,
    callada: bool,
    horario: Horario,
    /// Si ahora toca no molestar. `None`: aún no se ha mirado.
    toca: Option<bool>,
    /// Se quitó a mano mientras tocaba: hasta la próxima vez no se vuelve a poner.
    a_mano: bool,
    ida: Option<Ida>,
    /// Las que vuelven, y cuándo.
    luego: Vec<(f64, Vec<Value>)>,
    guardar: Option<f64>,
}

fn casa() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}
fn archivo() -> PathBuf {
    casa().join(".local/share/quickshell-notifications.json")
}
fn archivo_de_luego() -> PathBuf {
    casa().join(".local/share/quickshell-notifications-later.json")
}
/// Dura lo que la sesión: al volver a entrar se empieza de nuevo.
fn estado() -> PathBuf {
    carpeta().join("irishell-dnd")
}

fn leer(donde: &Path) -> Value {
    std::fs::read_to_string(donde).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// De una vez, para que quien lo lea no lo encuentre a medias.
pub fn escribir(donde: &Path, que: &str) {
    if cfg!(test) {
        return;
    }
    // En una casa recién estrenada puede que la carpeta aún no exista.
    if let Some(c) = donde.parent() {
        _ = std::fs::create_dir_all(c);
    }
    let parte = donde.with_extension("parte");
    let bien = std::fs::write(&parte, que).and_then(|()| std::fs::rename(&parte, donde));
    if let Err(e) = bien {
        eprintln!("irishell: {}: {e}", donde.display());
    }
}

impl Campana {
    pub fn nueva() -> Self {
        let mut c = Self::default();
        let d = leer(&archivo());
        c.cargar(&d, ms());
        let vuelve = |v: &Value| Some((v["at"].as_f64()?, v["entries"].as_array().filter(|e| !e.is_empty())?.clone()));
        c.luego = leer(&archivo_de_luego()).as_array().into_iter().flatten().filter_map(vuelve).collect();
        let s = std::fs::read_to_string(estado()).unwrap_or_default();
        (c.callada, c.a_mano) = (s.starts_with('1'), s.ends_with('1'));
        c.releer_horario();
        c
    }

    fn cargar(&mut self, d: &Value, ahora: f64) {
        let items = d["items"].as_array().into_iter().flatten().take(TOPE);
        self.guardadas = items.filter_map(|e| self.abrir(e)).filter(|g| g.ts > ahora - DIAS * 86_400_000.0).collect();
        self.sin_leer = d["unread"].as_f64().unwrap_or(0.0).max(0.0) as usize;
        self.sin_leer = self.sin_leer.min(self.guardadas.len());
    }

    fn abrir(&mut self, e: &Value) -> Option<Guardada> {
        // La app puede haber borrado la imagen que mandó.
        let foto = |k: &str| {
            let f = e[k].as_str().unwrap_or("");
            let sitio = f.strip_prefix("file://").unwrap_or(f);
            if sitio.starts_with('/') && !Path::new(sitio).is_file() { "" } else { sitio }.to_owned()
        };
        let cuerpo = if e["raw"].is_string() { &e["raw"] } else { &e["body"] };
        let n = json!({"app": e["appName"], "title": e["summary"], "body": cuerpo, "icon": foto("icon"), "face": foto("face")});
        self.serie += 1;
        Some(Guardada { serie: self.serie, nota: Nota::leer(&n, None), ts: e["ts"].as_f64()?, viva: false })
    }

    /// Como la escribe Quickshell, y además el texto tal como llegó.
    fn cerrar(g: &Guardada) -> Value {
        let n = &g.nota;
        let foto = |f: &Option<String>| match f.as_deref() {
            Some(f) if f.starts_with('/') => format!("file://{f}"),
            f => f.unwrap_or_default().to_owned(),
        };
        json!({
            "nid": if g.viva { n.id as i64 } else { -1 }, "appName": n.cruda.app, "summary": n.titulo,
            "body": limpiar(&n.cruda.cuerpo), "icon": foto(&n.icono), "face": foto(&n.cara), "ts": g.ts as i64,
            "raw": n.cruda.cuerpo
        })
    }

    fn cambia(&mut self, ahora: f64) {
        self.guardar.get_or_insert(ahora + POSO);
    }

    fn escribir_ya(&mut self) {
        self.guardar = None;
        let items: Vec<Value> = self.guardadas.iter().map(Self::cerrar).collect();
        let d = json!({"pid": std::process::id(), "unread": self.sin_leer, "items": items});
        escribir(&archivo(), &format!("{d}\n"));
    }

    /// Al cerrar la shell.
    pub fn acabar(&mut self) {
        if self.guardar.is_some() {
            self.escribir_ya();
        }
    }

    // ---- las que llegan

    /// La guarda. `callada`: es de algo silenciado, y no cuenta como nueva. Devuelve si hay que decirla.
    pub fn llega(&mut self, n: &Nota, callada: bool, ahora: f64) -> bool {
        if n.pasajera {
            return false;
        }
        let antes = self.guardadas.iter().position(|g| g.viva && n.id != 0 && g.nota.id == n.id && g.nota.de == n.de);
        let antes = antes.map(|i| self.guardadas.remove(i));
        self.serie += 1;
        self.guardadas.insert(0, Guardada { serie: self.serie, nota: n.clone(), ts: ms(), viva: true });
        self.guardadas.truncate(TOPE);
        if !callada && antes.is_none() {
            self.sin_leer += 1;
        }
        self.sin_leer = self.sin_leer.min(self.guardadas.len());
        self.cambia(ahora);
        !callada
    }

    pub fn cara(&mut self, de: Option<u64>, id: u64, cara: &str, ahora: f64) {
        if let Some(g) = self.guardadas.iter_mut().find(|g| g.viva && g.nota.id == id && g.nota.de == de) {
            g.nota.cara = Some(cara.to_owned());
            self.cambia(ahora);
        }
    }

    pub fn leidas(&mut self, ahora: f64) {
        if self.sin_leer > 0 {
            self.sin_leer = 0;
            self.cambia(ahora);
        }
    }

    // ---- no molestar

    pub fn callada(&self) -> bool {
        self.callada
    }

    pub fn callar(&mut self, si: bool) {
        self.callada = si;
        if self.toca == Some(true) {
            self.a_mano = !si;
        }
        self.recordar();
    }

    fn recordar(&self) {
        if cfg!(test) {
            return; // las pruebas no tocan los archivos de nadie
        }
        _ = std::fs::write(estado(), format!("{}{}", self.callada as u8, self.a_mano as u8));
    }

    /// Si está puesto, y de qué minuto del día a cuál.
    pub fn horario(&self) -> (bool, i64, i64) {
        let h = self.horario;
        if h == Horario::default() { (false, 23 * 60, 7 * 60) } else { (h.puesto, h.de, h.a) }
    }

    /// Lo escribe donde lo comparte con Quickshell.
    pub fn poner_horario(&mut self, puesto: bool, de: i64, a: i64) {
        let donde = casa().join(".config/osd-dnd.json");
        let mut v = leer(&donde);
        if !v.is_object() {
            if donde.exists() {
                return; // no se entiende: mejor no pisarlo
            }
            v = json!({});
        }
        (v["enabled"], v["start"], v["end"]) = (puesto.into(), de.into(), a.into());
        escribir(&donde, &format!("{v:#}\n"));
        self.releer_horario();
    }

    pub fn releer_horario(&mut self) {
        let v = leer(&casa().join(".config/osd-dnd.json"));
        let m = |k: &str, si_no| v[k].as_i64().unwrap_or(si_no);
        let h = Horario { puesto: v["enabled"] == true, de: m("start", 23 * 60), a: m("end", 7 * 60) };
        if h != self.horario {
            let nuevo = self.horario != Horario::default();
            (self.horario, self.toca) = (h, None);
            if nuevo {
                self.a_mano = false;
            }
        }
    }

    /// Solo cambia en los dos momentos del horario: en medio manda lo que se haga a mano.
    fn mirar_la_hora(&mut self, minuto: i64) -> bool {
        if !self.horario.puesto {
            self.toca = None;
            return false;
        }
        let (si, antes) = (self.horario.dentro(minuto), self.toca);
        if antes == Some(si) {
            return false;
        }
        self.toca = Some(si);
        let era = self.callada;
        if si {
            self.callada |= antes.is_some() || !self.a_mano;
        } else {
            self.a_mano = false;
            // La primera vez que se mira, lo que haya puesto a mano se queda.
            self.callada &= antes.is_none();
        }
        self.recordar();
        era != self.callada
    }

    // ---- quitar, con unos segundos para arrepentirse

    pub fn quitar(&mut self, cuales: &[u64], ahora: f64) {
        self.llevar(cuales, None, ahora);
    }

    fn llevar(&mut self, cuales: &[u64], luego: Option<f64>, ahora: f64) -> Vec<Value> {
        let entradas: Vec<Guardada> = self.guardadas.extract_if(.., |g| cuales.contains(&g.serie)).collect();
        if entradas.is_empty() {
            return Vec::new();
        }
        let v = entradas.iter().map(Self::cerrar).collect();
        let texto = match (luego, entradas.len()) {
            (Some(l), _) => {
                let t = reloj::local(l);
                format!("Vuelve a las {:02}:{:02}", t.tm_hour, t.tm_min)
            }
            (None, 1) => "1 notificación borrada".into(),
            (None, n) => format!("{n} notificaciones borradas"),
        };
        self.ida = Some(Ida { entradas, texto, luego, hasta: ahora + DESHACER });
        self.sin_leer = self.sin_leer.min(self.guardadas.len());
        self.cambia(ahora);
        v
    }

    /// Lo que se dice de lo último que se ha quitado.
    pub fn ida(&self) -> Option<&str> {
        self.ida.as_ref().map(|i| i.texto.as_str())
    }

    pub fn deshacer(&mut self, ahora: f64) {
        let Some(i) = self.ida.take() else { return };
        if let Some(l) = i.luego {
            self.luego.retain(|x| x.0 != l);
            self.escribir_luego();
        }
        self.devolver(i.entradas);
        self.cambia(ahora);
    }

    /// Cada una donde le toca por su hora.
    fn devolver(&mut self, v: Vec<Guardada>) {
        self.guardadas.extend(v);
        self.guardadas.sort_by(|a, b| b.ts.total_cmp(&a.ts));
        self.guardadas.truncate(TOPE);
    }

    // ---- más tarde

    pub fn mas_tarde(&mut self, cuales: &[u64], dentro_de: f64, ahora: f64) {
        let cuando = ms() + dentro_de * 1000.0;
        let v = self.llevar(cuales, Some(cuando), ahora);
        if !v.is_empty() {
            self.luego.push((cuando, v));
            self.luego.sort_by(|a, b| a.0.total_cmp(&b.0));
            self.escribir_luego();
        }
    }

    fn escribir_luego(&self) {
        let v: Vec<Value> = self.luego.iter().map(|(a, e)| json!({"at": *a as i64, "entries": e})).collect();
        escribir(&archivo_de_luego(), &format!("{}\n", Value::from(v)));
    }

    /// Las que ya tocan. La última de cada una se manda otra vez, y las de antes vuelven a su sitio.
    fn vuelven(&mut self, ahora: f64) -> Vec<Value> {
        let m = ms();
        let ya: Vec<_> = self.luego.extract_if(.., |l| l.0 <= m + 200.0).collect();
        if ya.is_empty() {
            return Vec::new();
        }
        self.escribir_luego();
        self.cambia(ahora);
        ya.into_iter()
            .map(|(_, mut v)| {
                let e = v.remove(0);
                let viejas = v.iter().filter_map(|e| self.abrir(e)).collect();
                self.devolver(viejas);
                let cuerpo = if e["raw"].is_string() { &e["raw"] } else { &e["body"] };
                json!({"app": e["appName"], "title": e["summary"], "body": cuerpo, "icon": e["icon"], "face": e["face"]})
            })
            .collect()
    }

    // ---- el tiempo

    /// Las que hay que volver a mandar, y si ha cambiado algo de lo que se ve.
    pub fn tic(&mut self, ahora: f64) -> (Vec<Value>, bool) {
        let t = reloj::local(ms());
        let mut cambia = self.mirar_la_hora((t.tm_hour * 60 + t.tm_min) as i64);
        if self.guardar.is_some_and(|g| g <= ahora) {
            self.escribir_ya();
        }
        cambia |= self.ida.take_if(|i| i.hasta <= ahora).is_some();
        (self.vuelven(ahora), cambia)
    }

    pub fn proximo(&self, ahora: f64) -> f64 {
        let mut v = self.guardar.unwrap_or(f64::INFINITY).min(self.ida.as_ref().map_or(f64::INFINITY, |i| i.hasta));
        if let Some(l) = self.luego.first() {
            v = v.min(ahora + ((l.0 - ms()) / 1000.0).clamp(0.0, SIESTA));
        }
        if self.horario.puesto {
            let t = reloj::local(ms());
            let m = (t.tm_hour * 60 + t.tm_min) as i64;
            let falta = [self.horario.de, self.horario.a].map(|h| (h - m - 1).rem_euclid(1440) + 1).into_iter().min();
            let segundos = falta.unwrap_or(1) as f64 * 60.0 - t.tm_sec as f64;
            v = v.min(ahora + segundos.clamp(0.5, SIESTA));
        }
        v
    }

    pub fn estado(&self) -> Value {
        json!({"count": self.guardadas.len(), "unread": self.sin_leer, "dnd": self.callada, "gone": self.ida(),
               "later": self.luego.iter().map(|l| l.1.len()).collect::<Vec<_>>()})
    }
}

/// Lo que puede dibujar Quickshell: se quedan b, i, u, a y br, se quitan las imágenes y lo demás se ve como texto.
fn limpiar(s: &str) -> String {
    let mut v = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(c) = resto.chars().next() {
        if c == '<'
            && let Some((cierra, nombre, atributos, sigue)) = etiqueta(resto)
        {
            let barra = if cierra { "/" } else { "" };
            match nombre.to_ascii_lowercase().as_str() {
                "img" => {}
                n @ ("b" | "i" | "u") => v.push_str(&format!("<{barra}{n}>")),
                "br" => v.push_str("<br>"),
                "a" if cierra => v.push_str("</a>"),
                "a" => v.push_str(&match direccion(atributos) {
                    Some(d) => format!("<a href=\"{}\">", d.replace('"', "&quot;")),
                    None => "<a>".into(),
                }),
                _ => v.push_str(&escapar(&resto[..resto.len() - sigue.len()])),
            }
            resto = sigue;
            continue;
        }
        match c {
            '\n' => v.push_str("<br>"),
            '<' => v.push_str("&lt;"),
            '>' => v.push_str("&gt;"),
            '&' if !es_entidad(resto) => v.push_str("&amp;"),
            c => v.push(c),
        }
        resto = &resto[c.len_utf8()..];
    }
    v
}

fn escapar(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>")
}

/// Si cierra, cómo se llama, lo que lleva detrás del nombre y lo que sigue.
fn etiqueta(s: &str) -> Option<(bool, &str, &str, &str)> {
    let fin = s[1..].find(['<', '>']).map(|i| i + 1).filter(|i| s.as_bytes()[*i] == b'>')?;
    let dentro = &s[1..fin];
    let (cierra, dentro) = dentro.strip_prefix('/').map_or((false, dentro), |d| (true, d));
    let n = dentro.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(dentro.len());
    (n > 0).then(|| (cierra, &dentro[..n], &dentro[n..], &s[fin + 1..]))
}

fn direccion(atributos: &str) -> Option<&str> {
    let i = atributos.to_ascii_lowercase().find("href")?;
    let v = atributos[i + 4..].trim_start().strip_prefix('=')?.trim_start();
    let comilla = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    v[1..].split_once(comilla).map(|p| p.0)
}

fn es_entidad(s: &str) -> bool {
    let Some(fin) = s.find(';').filter(|i| *i > 1 && *i < 12) else { return false };
    let d = &s[1..fin];
    match (d.strip_prefix("#x"), d.strip_prefix('#')) {
        (Some(h), _) => !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()),
        (_, Some(n)) => !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()),
        _ => d.chars().all(|c| c.is_ascii_alphabetic()),
    }
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use crate::nota::pruebas::nota;

    fn con(cuantas: u64) -> Campana {
        let mut c = Campana::default();
        for i in 1..=cuantas {
            c.llega(&nota(json!({"id": i, "app": "x", "title": format!("n{i}"), "body": "a <b>b</b>"})), false, 0.0);
            c.guardadas[0].ts = i as f64 * 1000.0;
        }
        c
    }
    fn titulos(c: &Campana) -> Vec<&str> {
        c.guardadas.iter().map(|g| g.nota.titulo.as_str()).collect()
    }

    #[test]
    fn guarda_y_cuenta() {
        let mut c = con(3);
        assert_eq!((titulos(&c), c.sin_leer), (vec!["n3", "n2", "n1"], 3));
        // La misma otra vez no cuenta dos veces, y pasa a ser la primera.
        c.llega(&nota(json!({"id": 1, "app": "x", "title": "otra"})), false, 0.0);
        assert_eq!((titulos(&c), c.sin_leer), (vec!["otra", "n3", "n2"], 3));
        assert!(!c.llega(&nota(json!({"id": 9, "app": "x", "title": "callada"})), true, 0.0));
        assert_eq!((c.guardadas.len(), c.sin_leer), (4, 3));
        c.llega(&nota(json!({"id": 10, "app": "x", "title": "p", "transient": true})), false, 0.0);
        assert_eq!(c.guardadas.len(), 4);
        assert_eq!(con(130).guardadas.len(), TOPE);
    }

    #[test]
    fn va_y_vuelve_del_archivo() {
        let c = con(2);
        let ahora = 5000.0;
        let items: Vec<Value> = c.guardadas.iter().map(Campana::cerrar).collect();
        assert_eq!(items[0]["body"], "a <b>b</b>");
        let mut d = Campana::default();
        d.cargar(&json!({"unread": 1, "items": items}), ahora);
        assert_eq!((titulos(&d), d.sin_leer), (vec!["n2", "n1"], 1));
        assert_eq!(d.guardadas[0].nota.cruda.cuerpo, "a <b>b</b>");
        d.cargar(&json!({"unread": 9, "items": items}), ahora + DIAS * 86_400_000.0);
        assert!(d.guardadas.is_empty() && d.sin_leer == 0);
        d.cargar(&json!([3]), 0.0);
        d.cargar(&json!({"unread": -4, "items": [3, null, {"ts": "x"}]}), 0.0);
        assert!(d.guardadas.is_empty());
    }

    #[test]
    fn se_puede_deshacer() {
        let mut c = con(4);
        let dos: Vec<u64> = c.guardadas.iter().filter(|g| g.nota.id % 2 == 0).map(|g| g.serie).collect();
        c.quitar(&dos, 1.0);
        assert_eq!((titulos(&c), c.ida()), (vec!["n3", "n1"], Some("2 notificaciones borradas")));
        c.deshacer(2.0);
        assert_eq!((titulos(&c), c.ida()), (vec!["n4", "n3", "n2", "n1"], None));
    }

    #[test]
    fn calla_a_sus_horas() {
        let mut c = Campana { horario: Horario { puesto: true, de: 23 * 60, a: 7 * 60 }, ..Default::default() };
        assert!(c.mirar_la_hora(23 * 60 + 5) && c.callada);
        c.callada = false; // a mano, sin tocar el archivo de la sesión
        assert!(!c.mirar_la_hora(3 * 60) && !c.callada);
        c.callada = true;
        assert!(c.mirar_la_hora(7 * 60) && !c.callada);
        assert!(c.mirar_la_hora(23 * 60) && c.callada);
        // Fuera de sus horas, al arrancar se queda como estuviera.
        let mut c = Campana { callada: true, horario: c.horario, ..Default::default() };
        assert!(!c.mirar_la_hora(12 * 60) && c.callada);
    }

    #[test]
    fn deja_el_texto_como_lo_quiere_quickshell() {
        assert_eq!(limpiar("a < b & c &amp; d\n<b>x</b>"), "a &lt; b &amp; c &amp; d<br><b>x</b>");
        assert_eq!(limpiar("<img src='x'/><script>y</script>"), "&lt;script&gt;y&lt;/script&gt;");
        assert_eq!(limpiar("<a href='https://a.b/?c=\"'>z</a>"), "<a href=\"https://a.b/?c=&quot;\">z</a>");
        assert_eq!(limpiar("<"), "&lt;");
    }
}
