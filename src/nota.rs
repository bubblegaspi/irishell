//! Una notificación de una app: lo que dice, ya leído.

use crate::apps::{self, App, Quien};
use crate::iconos;
use crate::marcas::{self, Estilo, Tramo};
use serde_json::Value;

#[derive(Clone, Default)]
pub struct Nota {
    pub id: u64,
    /// Quién la ha mandado por el socket, que es quien habla con la app.
    pub de: Option<u64>,
    pub app: String,
    pub titulo: String,
    pub cuerpo: Vec<Tramo>,
    pub icono: Option<String>,
    /// La imagen que trae: en un chat, la cara de quien escribe.
    pub cara: Option<String>,
    pub critica: bool,
    /// Segundos.
    pub dura: f64,
    /// Lo que se puede hacer con ella: cómo se llama para la app, y para quien la lee.
    pub botones: Vec<(String, String)>,
    /// Al pulsarla pasa algo.
    pub abre: bool,
    pub responde: bool,
    pub pista: String,
    pub conocida: Option<&'static App>,
    pub quien: Quien,
    pub grupo: String,
    /// Lo que no es un mensaje escrito (una foto, una llamada…) lleva su icono.
    pub signo: Option<char>,
    /// La app ya la ha cerrado: se queda como lo que se dijo antes.
    pub cerrada: bool,
    /// Tal como lo mandó la app, para guardarlo.
    pub cruda: Cruda,
    /// No merece la pena guardarla: el volumen de un reproductor, por ejemplo.
    pub pasajera: bool,
    /// Ya había llegado: se vuelve a mandar porque quien la tenía se ha reiniciado.
    pub repetida: bool,
}

#[derive(Clone, Default)]
pub struct Cruda {
    pub app: String,
    pub cuerpo: String,
}

/// Lo que llega por el socket.
pub enum Recado {
    Sale(Box<Nota>),
    /// La app la ha cerrado.
    Cierra(u64),
    /// Su imagen, que tarda un poco más.
    Cara(u64, String),
}

const DURA: f64 = 6.0;

impl Recado {
    /// `None`: no habla de notificaciones.
    pub fn leer(crudo: &str, de: Option<u64>) -> Option<Self> {
        let v: Value = serde_json::from_str(crudo).ok()?;
        if let Some(id) = v["notifClosed"].as_u64() {
            return Some(Self::Cierra(id));
        }
        if let Some(id) = v["notifFace"].as_u64() {
            return Some(Self::Cara(id, v["face"].as_str()?.to_owned()));
        }
        let n = &v["notif"];
        n.is_object().then(|| Self::Sale(Box::new(Nota::leer(n, de))))
    }
}

impl Nota {
    pub fn leer(v: &Value, de: Option<u64>) -> Self {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
        let (app, titulo, crudo) = (s("app"), s("title"), s("body"));
        let (web, cuerpo) = apps::web(&app, &crudo);
        let conocida = App::claude(&app, &titulo).or_else(|| App::de(&app, web.as_deref()));
        let cuerpo = match conocida {
            Some(a) if a.es_discord() => marcas::discord(cuerpo),
            Some(a) if a.chat => marcas::chat(cuerpo),
            _ => marcas::normal(cuerpo),
        };
        let acciones = v["actions"].as_array().map(Vec::as_slice).unwrap_or_default().iter();
        let acciones = acciones.filter_map(|a| Some((a["id"].as_str()?.to_owned(), a["text"].as_str()?.to_owned())));
        let (principal, botones): (Vec<_>, Vec<_>) = acciones.partition(|a| a.0 == "default");
        let mut n = Self {
            id: v["id"].as_u64().unwrap_or(0),
            de,
            quien: conocida.map(|a| Quien::de(a, &titulo)).unwrap_or_default(),
            app: match web {
                Some(w) => format!("{app} · {w}"),
                None => app,
            },
            titulo,
            icono: iconos::archivo(&s("icon")),
            cara: iconos::archivo(&s("face")),
            critica: v["critical"] == true,
            dura: v["timeout"].as_f64().filter(|t| *t > 0.0).map_or(DURA, |t| (t / 1000.0).min(15.0)),
            botones,
            abre: !principal.is_empty(),
            responde: v["reply"] == true,
            pista: s("placeholder"),
            conocida,
            grupo: String::new(),
            signo: None,
            cerrada: false,
            cruda: Cruda { app: s("app"), cuerpo: crudo.clone() },
            pasajera: v["transient"] == true,
            repetida: v["again"] == true,
            cuerpo,
        };
        n.grupo = n.agrupar();
        if conocida.is_some_and(App::es_discord) {
            n.traducir();
        }
        if conocida.is_some_and(|a| a.chat) && !n.critica {
            // Lo largo da tiempo a leerlo.
            let letras: usize = n.cuerpo.iter().map(|t| t.texto.chars().count()).sum();
            n.dura = n.dura.max((4.0 + letras as f64 / 22.0).min(12.0));
        }
        n
    }

    /// Lo que Discord cuenta con una frase hecha: la foto que no se ve, la pegatina, la llamada… Las frases son las de su
    /// aplicación, en español de aquí y de allí y en inglés.
    fn traducir(&mut self) {
        let todo = marcas::plano(&self.cuerpo);
        let t = todo.trim();
        let tras = |v: &[&str]| v.iter().find_map(|p| t.strip_prefix(p)).map(|r| r.trim().to_owned());
        let es = |v: &[&str]| v.contains(&t);
        let poner = |n: &mut Self, signo: char, texto: &str| {
            n.signo = Some(signo);
            n.cuerpo = vec![Tramo { texto: texto.to_owned(), e: Estilo::default() }];
        };
        if let Some(a) = tras(&["Subió ", "Subido: ", "Uploaded "]).filter(|a| extension(a).is_some()) {
            let signo = match extension(&a).as_deref() {
                Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "heic" | "bmp") => '\u{f02e9}',
                Some("mp4" | "webm" | "mov" | "mkv" | "avi" | "m4v") => '\u{f0567}',
                Some("mp3" | "ogg" | "wav" | "flac" | "m4a" | "opus") => '\u{f075a}',
                _ => '\u{f0214}',
            };
            poner(self, signo, &a);
        } else if let Some(s) = tras(&["Sticker enviado: ", "Sent a sticker: "]) {
            poner(self, '\u{f0785}', &s);
        } else if let Some(p) = tras(&["[encuesta] ", "[poll] "]) {
            poner(self, '\u{f021f}', &p);
        } else if es(&["Sent a voice message", "Enviaste un mensaje de voz", "Mensaje de voz enviado"]) {
            poner(self, '\u{f036c}', "Mensaje de voz");
        } else if es(&["Forwarded a message", "Reenvió un mensaje", "Ha reenviado un mensaje"]) {
            poner(self, '\u{f0496}', "Mensaje reenviado");
        } else if es(&["Sent a friend request.", "Ha enviado una solicitud de amistad."]) {
            poner(self, '\u{f0014}', "Quiere ser tu amigo o amiga");
            self.quien.chip = "Solicitud".into();
        } else if es(&["Accepted your friend request.", "Ha aceptado tu solicitud de amistad."]) {
            poner(self, '\u{f0008}', "Ha aceptado tu solicitud");
            self.quien.chip = "Amistad".into();
        } else if t == "GIF" {
            poner(self, '\u{f0d78}', "GIF");
        } else if let Some(hace) = t.strip_prefix(self.quien.autor.as_str()).filter(|_| !self.quien.autor.is_empty()) {
            // Los mensajes del sistema empiezan por quien lo hizo, que ya está en la cabecera.
            let hace = hace.trim();
            let signo = match hace {
                "started a call." | "inició una llamada." | "ha iniciado una llamada." => '\u{f03f2}',
                "pinned a message to this channel." | "ha fijado un mensaje en este canal." => '\u{f0403}',
                _ => return,
            };
            let mut c = hace.trim_end_matches('.').chars();
            let hace: String = c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default();
            poner(self, signo, &hace);
        }
    }

    /// Las de la misma comparten tarjeta. En un canal da igual quién escriba. Es también con lo que se silencia: tiene que
    /// ser igual que `groupKey` de `Brands.qml`.
    fn agrupar(&self) -> String {
        match self.conocida {
            None => self.app.clone(),
            Some(a) if !a.chat => a.clave.into(),
            Some(a) if a.es_discord() && self.quien.chip != "Directo" => {
                format!("{}\n{}, {}", a.clave, self.quien.chip, self.quien.lugar)
            }
            Some(a) => format!("{}\n{}", a.clave, self.quien.autor),
        }
    }

    /// Con lo que se silencia la app entera.
    pub fn clave(&self) -> &str {
        self.conocida.map_or(&self.cruda.app, |a| a.clave)
    }

    /// Cómo se llama la app para quien la lee.
    pub fn nombre(&self) -> &str {
        self.conocida.map_or(&self.app, |a| a.nombre)
    }

    pub fn es_chat(&self) -> bool {
        self.conocida.is_some_and(|a| a.chat)
    }
}

/// La de un nombre de archivo, en minúsculas.
fn extension(nombre: &str) -> Option<String> {
    let (antes, ext) = nombre.rsplit_once('.')?;
    let bien = !antes.is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric());
    bien.then(|| ext.to_lowercase())
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use serde_json::json;

    pub fn nota(v: Value) -> Nota {
        match Recado::leer(&json!({ "notif": v }).to_string(), None) {
            Some(Recado::Sale(n)) => *n,
            _ => panic!("no es una notificación"),
        }
    }

    fn discord(titulo: &str, cuerpo: &str) -> Nota {
        nota(json!({"id": 1, "app": "discord", "title": titulo, "body": cuerpo}))
    }

    #[test]
    fn distingue_los_recados() {
        assert!(matches!(Recado::leer(r#"{"notifClosed": 4}"#, None), Some(Recado::Cierra(4))));
        assert!(matches!(Recado::leer(r#"{"notifFace": 4, "face": "/a"}"#, None), Some(Recado::Cara(4, _))));
        for no in [r#"{"text": "un aviso"}"#, r#"{"notif": 3}"#, r#"{"notifFace": 4}"#, "", "[]"] {
            assert!(Recado::leer(no, None).is_none());
        }
        let n =
            nota(json!({"id": 7, "app": "x", "actions": [{"id": "default", "text": ""}, {"id": "a", "text": "Sí"}, 3],
            "timeout": 90000, "critical": true}));
        assert!(n.abre && n.botones == [("a".into(), "Sí".into())] && n.dura == 15.0 && n.critica);
    }

    #[test]
    fn traduce_las_frases_de_discord() {
        let ver = |cuerpo| {
            let n = discord("Ana", cuerpo);
            (n.signo.is_some(), marcas::plano(&n.cuerpo))
        };
        assert_eq!(ver("Subió IMG_2034.PNG"), (true, "IMG_2034.PNG".into()));
        assert_eq!(ver("Subió la escalera"), (false, "Subió la escalera".into()));
        assert_eq!(ver("Sticker enviado: Wumpus"), (true, "Wumpus".into()));
        assert_eq!(ver("Ana inició una llamada."), (true, "Inició una llamada".into()));
        assert_eq!(ver("Ana es una crack"), (false, "Ana es una crack".into()));
        assert_eq!(discord("ana", "Ha enviado una solicitud de amistad.").quien.chip, "Solicitud");
        assert!(!discord("", "").responde);
    }

    #[test]
    fn junta_por_conversacion() {
        let canal =
            |quien: &str| discord(&format!("\u{2068}{quien}\u{2069} (\u{2068}#a\u{2069}, \u{2068}B\u{2069})"), "x");
        assert_eq!(canal("Ana").grupo, canal("Luis").grupo);
        assert_ne!(discord("Ana", "x").grupo, discord("Luis", "x").grupo);
    }

    #[test]
    fn lo_largo_dura_mas() {
        assert_eq!(discord("Ana", "hola").dura, 6.0);
        assert_eq!(discord("Ana", &"hola ".repeat(200)).dura, 12.0);
    }
}
