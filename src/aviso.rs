//! Los avisos: qué dice cada uno, si toca enseñarlo y cómo, y la cola de los que esperan.

use crate::color::leer;
use egui::Color32;
use serde_json::Value;
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Nivel {
    #[default]
    Normal,
    Ojo,
    Critico,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Estilo {
    #[default]
    General,
    Volumen,
    Brillo,
    Temporizador,
    Musica,
    Temperatura,
    Carga,
    Bateria,
    Captura,
    Bloqueos,
    Descarga,
    Claude,
    Interruptor,
    Tema,
}

/// En qué parte de la pantalla sale.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Sitio {
    pub arriba: bool,
    /// -1 a la izquierda, 0 en el centro, 1 a la derecha.
    pub lado: i8,
}

/// Uno, tal como lo cuentan watchles y Quickshell. Los campos están en el README.
#[derive(Clone, Default)]
pub struct Aviso {
    pub id: Option<String>,
    pub fuente: String,
    pub estilo: Estilo,
    pub nivel: Nivel,
    pub icono: Option<char>,
    pub texto: String,
    pub sub: String,
    pub valor: Option<f32>,
    /// Lo que cuenta se ha apagado: sale gris.
    pub callado: bool,
    /// Segundos.
    pub dura: f64,
    pub tinte: Option<Color32>,
    /// Se puede pulsar.
    pub pulsable: bool,
    pub carpeta: Option<String>,
    pub pixeles: Vec<String>,
    pub color_pixel: Option<Color32>,
    /// Claude pregunta algo.
    pub pide: bool,
    /// Un archivo o una dirección: la captura, o la carátula.
    pub foto: Option<String>,
    pub video: bool,
    pub suena: bool,
    /// Por dónde va la canción y lo que dura, en segundos.
    pub va: f64,
    pub largo: f64,
    /// De qué es la medida: «CPU», «RAM».
    pub que: String,
    pub num: Option<f32>,
    pub limite: Option<f32>,
    pub historia: Vec<f32>,
    pub colores: Vec<Color32>,
    /// Es el de los números, y no el de las mayúsculas.
    pub numeros: bool,
    pub archivo: String,
    pub extension: String,
    /// Quien lo ha mandado dice que hay un juego en marcha.
    juego: bool,

    // Lo que decide `resolver`.
    pub mini: bool,
    pub sitio: Sitio,

    /// Como llegó, para devolvérselo a quien lo mandó si se pulsa.
    pub crudo: String,
    pub de: Option<u64>,
}

impl Aviso {
    /// `None` si no es un aviso o no dice nada.
    pub fn leer(crudo: &str, de: Option<u64>) -> Option<Self> {
        let v: Value = serde_json::from_str(crudo).ok()?;
        let s = |k: &str| match &v[k] {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        let quiza = |k: &str| Some(s(k)).filter(|s| !s.is_empty());
        let n = |k: &str| v[k].as_f64().filter(|n| n.is_finite());
        let si = |k: &str| v[k] == true;
        let lista = |k: &str| v[k].as_array().map(Vec::as_slice).unwrap_or_default();
        let color = |k: &str| quiza(k).map(|c| leer(&c));
        let texto = quiza("text")?;
        let estilo = match s("style").as_str() {
            "volume" => Estilo::Volumen,
            "brightness" => Estilo::Brillo,
            "timer" => Estilo::Temporizador,
            "media" => Estilo::Musica,
            "temp" => Estilo::Temperatura,
            "load" => Estilo::Carga,
            "battery" => Estilo::Bateria,
            "capture" => Estilo::Captura,
            "locks" => Estilo::Bloqueos,
            "download" => Estilo::Descarga,
            "claude" => Estilo::Claude,
            "toggle" => Estilo::Interruptor,
            "theme" => Estilo::Tema,
            _ => Estilo::General,
        };
        let pulsa = ["open", "gallery", "edit", "clip"].iter().any(|k| quiza(k).is_some()) || si("power");
        Some(Self {
            id: quiza("id"),
            fuente: s("source"),
            estilo,
            nivel: match s("level").as_str() {
                "critical" => Nivel::Critico,
                "warning" => Nivel::Ojo,
                _ => Nivel::Normal,
            },
            icono: s("icon").chars().next(),
            texto,
            sub: s("subtitle"),
            valor: n("value").map(|n| n as f32),
            callado: si("muted"),
            dura: n("timeout").unwrap_or(1300.0).clamp(0.0, 600_000.0) / 1000.0,
            tinte: color("tint"),
            // Sin Quickshell, los clips y el apagado no tienen quien los enseñe.
            pulsable: pulsa && (de.is_some() || abre(&v).is_some()),
            carpeta: quiza("open"),
            pixeles: lista("pixels").iter().filter_map(|p| p.as_str().map(str::to_owned)).collect(),
            color_pixel: color("pixelColor"),
            pide: si("ask"),
            foto: quiza("image").or_else(|| quiza("art")),
            video: si("video"),
            suena: v["playing"] != false,
            va: n("at").unwrap_or(0.0).max(0.0),
            largo: n("len").unwrap_or(0.0).max(0.0),
            que: s("what"),
            num: n("num").map(|n| n as f32),
            limite: n("limit").filter(|n| *n > 0.0).map(|n| n as f32),
            historia: lista("hist").iter().filter_map(|h| h.as_f64()).map(|h| h as f32).collect(),
            colores: lista("colors").iter().filter_map(|c| c.as_str().map(leer)).collect(),
            numeros: v["lock"] == "num",
            archivo: quiza("file").unwrap_or_else(|| s("text")),
            extension: s("ext"),
            juego: si("game"),
            mini: false,
            sitio: Sitio::default(),
            crudo: crudo.to_owned(),
            de,
        })
    }

    /// El valor, de 0 a 1.
    pub fn v(&self) -> f32 {
        self.valor.unwrap_or(0.0).clamp(0.0, 1.0)
    }

    pub fn critico(&self) -> bool {
        self.nivel == Nivel::Critico
    }

    /// Es del mismo que `otro`: lo pone al día en vez de ser otro aviso.
    pub fn mismo(&self, otro: &Self) -> bool {
        self.id.is_some() && self.id == otro.id
    }

    /// Lo que se está haciendo en este momento no espera.
    fn directo(&self) -> bool {
        ["volume", "brightness", "mic", "audio_output", "locks", "theme-cycle"].contains(&self.fuente.as_str())
    }

    /// El tamaño y el sitio, según `osd-settings.json`. `None` si no toca enseñarlo.
    pub fn resolver(mut self, ajustes: &Value, llena: impl FnOnce() -> bool) -> Option<Self> {
        /// Los que por defecto se ven, en pequeño, encima de algo a pantalla completa.
        const EN_PEQUENO: [&str; 9] =
            ["volume", "brightness", "mic", "locks", "audio_output", "timer", "gamemode", "clips", "power"];
        let osd = &ajustes["osd"];
        let suyo = &osd["sources"][self.fuente.as_str()];
        let modo = suyo["mode"].as_str().unwrap_or("normal");
        if !self.critico() {
            if modo == "off" {
                return None;
            }
            self.mini = self.juego && self.fuente != "gamemode" || modo == "mini" || osd["size"] == "compact";
            if llena() {
                let general = osd["fullscreenDefault"].as_str().unwrap_or("off");
                let si_no = if EN_PEQUENO.contains(&self.fuente.as_str()) { "mini" } else { general };
                match suyo["fullscreen"].as_str().filter(|r| !r.is_empty()).unwrap_or(si_no) {
                    "off" => return None,
                    "mini" => self.mini = true,
                    _ => {}
                }
            }
        }
        self.sitio = match suyo["position"].as_str().or(osd["position"].as_str()).unwrap_or("bottom") {
            "top" => Sitio { arriba: true, lado: 0 },
            "top-left" => Sitio { arriba: true, lado: -1 },
            "top-right" => Sitio { arriba: true, lado: 1 },
            "bottom-left" => Sitio { arriba: false, lado: -1 },
            "bottom-right" => Sitio { arriba: false, lado: 1 },
            _ => Sitio::default(),
        };
        Some(self)
    }
}

/// El fondo de un aviso se enseña en la galería que digan los ajustes.
pub const GALERIA: &str = "galeria";

/// Lo que se abre al pulsarlo, si no hay a quién decírselo: el programa y con qué.
pub fn abre(v: &Value) -> Option<(&'static str, Vec<String>)> {
    let s = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    match s("gallery") {
        Some(fondo) => Some((GALERIA, vec!["--ver".into(), fondo])),
        None => match s("edit") {
            Some(captura) => Some(("irishot", vec!["edit".into(), captura])),
            None => s("open").map(|que| ("xdg-open", vec![que])),
        },
    }
}

/// Es una captura que editar: la abre `irishot`, la haya dado quien la haya dado.
pub fn se_edita(v: &Value) -> bool {
    abre(v).is_some_and(|(programa, _)| programa == "irishot")
}

/// Lo que tiene que llevar uno en la pantalla antes de dejar paso, en segundos.
const MINIMO: f64 = 0.7;
const MINIMO_DIRECTO: f64 = 0.2;
const MAXIMO: usize = 8;

/// El que se ve y los que esperan. Uno con el mismo `id` pone al día al que se ve; los demás esperan a que lleve un
/// momento. Los críticos se saltan la cola y se quedan todo su tiempo.
#[derive(Default)]
pub struct Cola {
    pub actual: Option<Aviso>,
    /// Se está viendo. Si no, `actual` es el último, que ya se va.
    pub puesto: bool,
    desde: f64,
    hasta: f64,
    esperan: VecDeque<Aviso>,
}

impl Cola {
    /// `true` si ha cambiado lo que se ve.
    pub fn llega(&mut self, a: Aviso, ahora: f64) -> bool {
        let ya = self.actual.as_ref().filter(|_| self.puesto);
        if ya.is_none_or(|x| a.mismo(x) || a.critico() && !x.critico()) {
            self.poner(a, ahora);
            return true;
        }
        self.esperan.retain(|e| !a.mismo(e));
        if a.directo() {
            self.esperan.push_front(a);
        } else {
            self.esperan.push_back(a);
        }
        if self.esperan.len() > MAXIMO {
            self.esperan.remove(1); // el más viejo, menos el que va a salir ya
        }
        false
    }

    fn poner(&mut self, a: Aviso, ahora: f64) {
        if !self.puesto || self.actual.as_ref().is_none_or(|x| !a.mismo(x)) {
            self.desde = ahora;
        }
        self.hasta = ahora + a.dura;
        (self.actual, self.puesto) = (Some(a), true);
    }

    /// Cuándo hay que pasar al siguiente, o quitar el que está.
    pub fn proximo(&self) -> f64 {
        if !self.puesto {
            return f64::INFINITY;
        }
        match self.esperan.front() {
            Some(e) if !self.actual.as_ref().is_some_and(Aviso::critico) => {
                self.hasta.min(self.desde + if e.directo() { MINIMO_DIRECTO } else { MINIMO })
            }
            _ => self.hasta,
        }
    }

    /// `true` si ha cambiado lo que se ve.
    pub fn tic(&mut self, ahora: f64) -> bool {
        if ahora < self.proximo() {
            return false;
        }
        match self.esperan.pop_front() {
            Some(a) => self.poner(a, ahora),
            None => self.puesto = false,
        }
        true
    }

    /// Lo han pulsado.
    pub fn quitar(&mut self) {
        self.puesto = false;
    }

    pub fn cuantos(&self) -> usize {
        self.esperan.len()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn a(fuente: &str, mas: Value) -> Aviso {
        let mut v = json!({"id": fuente, "source": fuente, "text": fuente});
        v.as_object_mut().unwrap().extend(mas.as_object().unwrap().clone());
        Aviso::leer(&v.to_string(), None).unwrap()
    }

    fn se_ve(c: &Cola) -> Option<&str> {
        c.actual.as_ref().filter(|_| c.puesto).map(|a| a.fuente.as_str())
    }

    #[test]
    fn sin_texto_no_hay_aviso() {
        for malo in ["", "[]", "{}", "{\"text\": \"\"}", "3", "{\"text\": \"a\""] {
            assert!(Aviso::leer(malo, None).is_none(), "{malo}");
        }
        let v = Aviso::leer(r#"{"text": 5, "value": "x", "hist": [1, null, 0.5], "timeout": -3}"#, None).unwrap();
        assert_eq!((v.texto.as_str(), v.valor, v.historia.len(), v.dura), ("5", None, 2, 0.0));
    }

    #[test]
    fn el_mismo_se_pone_al_dia_y_otro_espera() {
        let mut c = Cola::default();
        assert!(c.llega(a("volume", json!({})), 0.0));
        assert!(c.llega(a("volume", json!({"value": 0.5})), 0.5));
        assert!(!c.llega(a("usb", json!({})), 0.6));
        assert_eq!(c.proximo(), 0.7); // cuenta desde que salió, no desde el último cambio
        assert!(!c.tic(0.69) && c.tic(0.71));
        assert_eq!(se_ve(&c), Some("usb"));
        assert!(c.tic(2.02));
        assert_eq!((se_ve(&c), c.proximo()), (None, f64::INFINITY));
    }

    #[test]
    fn lo_directo_pasa_delante_y_lo_critico_no_espera() {
        let mut c = Cola::default();
        c.llega(a("usb", json!({})), 0.0);
        c.llega(a("capture", json!({})), 0.0);
        c.llega(a("volume", json!({})), 0.1);
        assert!(c.tic(0.2));
        assert_eq!(se_ve(&c), Some("volume"));
        assert!(c.llega(a("system", json!({"level": "critical", "timeout": 5000})), 0.3));
        assert_eq!((se_ve(&c), c.cuantos()), (Some("system"), 1));
        assert!(!c.tic(5.2) && c.tic(5.4));
        assert_eq!(se_ve(&c), Some("capture"));
    }

    #[test]
    fn no_se_acumulan() {
        let mut c = Cola::default();
        c.llega(a("x", json!({})), 0.0);
        for i in 0..20 {
            c.llega(a(&format!("n{i}"), json!({})), 0.0);
        }
        c.llega(a("n19", json!({})), 0.0);
        assert_eq!(c.cuantos(), MAXIMO);
        c.tic(1.0);
        assert_eq!(se_ve(&c), Some("n0"));
    }

    #[test]
    fn las_capturas_se_editan_en_irishot() {
        let v = json!({"edit": "/tmp/a.png", "open": "/tmp"});
        assert_eq!(abre(&v), Some(("irishot", vec!["edit".into(), "/tmp/a.png".into()])));
        assert!(se_edita(&v) && !se_edita(&json!({"open": "/tmp"})));
    }

    #[test]
    fn hace_caso_a_los_ajustes() {
        let aj = json!({"osd": {"position": "bottom-right", "sources": {
            "media": {"fullscreen": "same"}, "usb": {"mode": "off"}, "theme": {"position": "top"}}}});
        let r = |f: &str, mas: Value, llena: bool| a(f, mas).resolver(&aj, || llena);
        assert_eq!(r("volume", json!({}), false).unwrap().sitio, Sitio { arriba: false, lado: 1 });
        assert_eq!(r("theme", json!({}), false).unwrap().sitio, Sitio { arriba: true, lado: 0 });
        assert!(r("usb", json!({}), false).is_none());
        assert!(!r("usb", json!({"level": "critical"}), true).unwrap().mini);
        // A pantalla completa: unos se callan, otros se encogen y los que se diga siguen igual.
        assert!(r("downloads", json!({}), true).is_none());
        assert!(r("volume", json!({}), true).unwrap().mini);
        assert!(!r("media", json!({}), true).unwrap().mini);
        assert!(r("volume", json!({"game": true}), false).unwrap().mini);
        assert!(!r("gamemode", json!({"game": true}), false).unwrap().mini);
    }
}
