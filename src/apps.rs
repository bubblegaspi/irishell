//! Las apps y las webs con tarjeta propia: su logo, su color y cómo cuentan quién escribe. Es `Brands.qml`, la lista de
//! Quickshell: lo que se añada va en los dos sitios mientras la campana siga allí.

use crate::color::{leer, mezcla};
use crate::marcas;
use egui::Color32;

pub struct App {
    pub clave: &'static str,
    pub nombre: &'static str,
    pub logo: char,
    color: &'static str,
    /// Una tarjeta por conversación.
    pub chat: bool,
    /// Cómo empieza su nombre; con `*` delante, lo que lleva dentro.
    apps: Nombres,
    /// Sus páginas, también con algo delante; con `=`, solo esa.
    webs: Nombres,
}

type Nombres = &'static [&'static str];

const fn app(
    clave: &'static str,
    nombre: &'static str,
    logo: char,
    color: &'static str,
    chat: bool,
    apps: Nombres,
    webs: Nombres,
) -> App {
    App { clave, nombre, logo, color, chat, apps, webs }
}

#[rustfmt::skip]
static APPS: [App; 15] = [
    app("discord", "Discord", '\u{f1ff}', "#5865f2", true, &["discord", "vesktop", "legcord", "webcord", "equibop"], &["discord.com"]),
    app("whatsapp", "WhatsApp", '\u{f232}', "#1fa855", true, &["*whatsapp", "*zapzap"], &["whatsapp.com"]),
    app("telegram", "Telegram", '\u{f2c6}', "#2a9bd8", true, &["*telegram", "*ayugram", "*64gram"], &["telegram.org"]),
    app("instagram", "Instagram", '\u{f16d}', "#d6336c", true, &[], &["instagram.com"]),
    app("messenger", "Messenger", '\u{f25f}', "#1877f2", true, &[], &["messenger.com", "facebook.com"]),
    app("slack", "Slack", '\u{f198}', "#8a3f8c", true, &["slack"], &["slack.com"]),
    app("steam", "Steam", '\u{f1b6}', "#2f7fb8", false, &["steam"], &["steampowered.com", "steamcommunity.com"]),
    app("spotify", "Spotify", '\u{f1bc}', "#1aa34a", false, &["spotify"], &["spotify.com"]),
    app("gmail", "Gmail", '\u{f02ab}', "#d93f33", false, &[], &["=mail.google.com"]),
    app("calendar", "Google Calendar", '\u{f00ed}', "#3b78e7", false, &[], &["=calendar.google.com"]),
    app("mail", "Correo", '\u{f01ee}', "#2f74c8", false, &["*thunderbird", "*geary", "*evolution", "*mailspring"], &["outlook.com", "outlook.live.com", "outlook.office.com"]),
    app("youtube", "YouTube", '\u{f05c3}', "#e0322b", false, &[], &["youtube.com"]),
    app("twitch", "Twitch", '\u{f1e8}', "#9146ff", false, &["*twitch"], &["twitch.tv"]),
    app("reddit", "Reddit", '\u{f1a1}', "#e8501c", false, &[], &["reddit.com"]),
    app("github", "GitHub", '\u{f09b}', "#6e7681", false, &["github"], &["github.com"]),
];

/// Las de Claude Code las manda kitty: se conocen por el título.
static CLAUDE: App = app("claude", "Claude Code", ' ', "#d97757", false, &[], &[]);
/// Su logo no es una letra, sino un dibujo que va dentro del programa.
pub const LOGO_DE_CLAUDE: &str = "dentro:claude";

const NAVEGADORES: [&str; 6] = ["helium", "chrom", "brave", "vivaldi", "opera", "edge"];

impl App {
    /// Si viene de una página, manda la página: el navegador es lo de menos.
    pub fn de(app: &str, web: Option<&str>) -> Option<&'static Self> {
        let app = app.to_lowercase();
        APPS.iter().find(|a| match web {
            Some(w) => a.webs.iter().any(|s| match s.strip_prefix('=') {
                Some(s) => w == s,
                None => w.strip_suffix(s).is_some_and(|antes| antes.is_empty() || antes.ends_with('.')),
            }),
            None => a.apps.iter().any(|s| match s.strip_prefix('*') {
                Some(s) => app.contains(s),
                None => app.starts_with(s),
            }),
        })
    }

    pub fn claude(app: &str, titulo: &str) -> Option<&'static Self> {
        let resto = titulo.strip_prefix("Claude Code").map(str::trim_start);
        (app == "Claude Code" || resto.is_some_and(|r| r.is_empty() || r.starts_with('·'))).then_some(&CLAUDE)
    }

    pub fn es_claude(&self) -> bool {
        self.clave == "claude"
    }

    pub fn color(&self) -> Color32 {
        leer(self.color)
    }

    /// El mismo, para que se lea como texto sobre el cristal.
    pub fn letra(&self, claro: bool) -> Color32 {
        let (hacia, cuanto) = if claro { (Color32::BLACK, 0.35) } else { (Color32::WHITE, 0.64) };
        mezcla(self.color(), hacia, cuanto)
    }

    pub fn es_discord(&self) -> bool {
        self.clave == "discord"
    }
}

/// Los navegadores ponen la página al principio: `web.whatsapp.com`, una línea vacía y el mensaje. Se separan.
pub fn web<'a>(app: &str, cuerpo: &'a str) -> (Option<String>, &'a str) {
    let app = app.to_lowercase();
    let nada = (None, cuerpo);
    if !NAVEGADORES.iter().any(|n| app.contains(n)) {
        return nada;
    }
    let suyo = cuerpo.trim_start();
    let saltos = ["\n", "<br>", "<br/>", "<br />"];
    let Some(fin) = saltos.iter().filter_map(|s| suyo.find(s)).min() else { return nada };
    let linea = marcas::plano(&marcas::normal(&suyo[..fin])).to_lowercase();
    let linea = linea.strip_prefix("https://").or(linea.strip_prefix("http://")).unwrap_or(&linea);
    let w = linea.trim_end_matches('/');
    let partes: Vec<&str> = w.split('.').collect();
    let bien = |p: &&str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let acaba = partes.last().is_some_and(|p| p.len() >= 2 && p.chars().all(|c| c.is_ascii_alphabetic()));
    if partes.len() < 2 || !partes.iter().all(bien) || !acaba {
        return nada;
    }
    let mut resto = suyo[fin..].trim_start();
    while let Some(r) = saltos.iter().find_map(|s| resto.strip_prefix(s)) {
        resto = r.trim_start();
    }
    (Some(w.to_owned()), resto)
}

/// Quién escribe y desde dónde.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Quien {
    pub autor: String,
    /// Lo que va en la pastilla: el canal, el grupo, o la app.
    pub chip: String,
    /// La categoría del canal.
    pub lugar: String,
}

impl Quien {
    /// Discord lo pone todo en el título: «autor (#canal, categoría)» en un servidor, «autor (grupo)» en un grupo y solo
    /// el autor en un mensaje directo.
    pub fn de(a: &App, titulo: &str) -> Self {
        let limpio: String = titulo.chars().filter(|c| !('\u{2066}'..='\u{2069}').contains(c)).collect();
        let limpio = limpio.trim();
        let solo = |chip: &str| Self { autor: limpio.into(), chip: chip.into(), lugar: String::new() };
        if a.es_claude() {
            let cual = limpio.strip_prefix("Claude Code").unwrap_or(limpio).trim_start_matches(['·', ' ']);
            let (autor, chip) = if cual.is_empty() { (a.nombre, "") } else { (cual, a.nombre) };
            return Self { autor: autor.into(), chip: chip.into(), lugar: String::new() };
        }
        if !a.es_discord() {
            return solo(a.nombre);
        }
        // Los paréntesis de un apodo no son un canal: Discord marca sus partes, y sin marcas solo vale «(#».
        let partes: Vec<&str> =
            titulo.split('\u{2068}').skip(1).map(|p| p.split('\u{2069}').next().unwrap_or(p).trim()).collect();
        let (autor, donde, lugar) = match partes[..] {
            [autor, donde, lugar, ..] => (autor, donde, lugar),
            [autor, donde] => (autor, donde, ""),
            _ => match limpio.strip_suffix(')').and_then(|l| l.split_once(" (#").map(|p| (p, l))) {
                Some(((autor, _), l)) => {
                    let (donde, lugar) = l[autor.len() + 2..].split_once(", ").unwrap_or((&l[autor.len() + 2..], ""));
                    (autor, donde, lugar)
                }
                None => return solo("Directo"),
            },
        };
        // Los hilos van entre comillas, con el canal en el que están.
        let hilo = donde.len() > 2 && donde.starts_with('"') && donde.ends_with('"');
        let lugar = if hilo && !lugar.is_empty() { format!("Hilo en {lugar}") } else { lugar.into() };
        Self { autor: autor.into(), chip: if hilo { donde.trim_matches('"') } else { donde }.into(), lugar }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_las_apps() {
        let de = |app, web| App::de(app, web).map(|a| a.clave);
        assert_eq!(de("discord", None), Some("discord"));
        assert_eq!(de("org.telegram.desktop", None), Some("telegram"));
        assert_eq!(de("Helium", Some("web.whatsapp.com")), Some("whatsapp"));
        assert_eq!(de("Helium", Some("mail.google.com")), Some("gmail"));
        assert_eq!(de("Helium", Some("nodiscord.com")), None);
        assert_eq!(de("mi discord", None), None);
    }

    #[test]
    fn conoce_a_claude_por_el_titulo() {
        let q = |t| App::claude("kitty", t).map(|a| Quien::de(a, t)).map(|q| [q.autor, q.chip]);
        assert_eq!(q("Claude Code"), Some(["Claude Code".into(), String::new()]));
        assert_eq!(q("Claude Code · irishell"), Some(["irishell".into(), "Claude Code".into()]));
        assert!(q("Claude Codex").is_none() && q("Otra cosa").is_none());
    }

    #[test]
    fn separa_la_pagina_del_mensaje() {
        assert_eq!(web("Helium", "web.whatsapp.com\n\nhola"), (Some("web.whatsapp.com".into()), "hola"));
        let enlace = "<a href=\"https://github.com/\">github.com</a><br><br>PR nuevo";
        assert_eq!(web("Chromium", enlace), (Some("github.com".into()), "PR nuevo"));
        assert_eq!(web("discord", "a.com\n\nhola").0, None);
        assert_eq!(web("Helium", "bueno...\nhola"), (None, "bueno...\nhola"));
        assert_eq!(web("Helium", "").0, None);
    }

    #[test]
    fn sabe_quien_escribe_en_discord() {
        let d = App::de("discord", None).unwrap();
        let q = |t: &str| {
            let q = Quien::de(d, t);
            [q.autor, q.chip, q.lugar]
        };
        assert_eq!(
            q("\u{2068}Ana\u{2069} (\u{2068}#música\u{2069}, \u{2068}Canales\u{2069})"),
            ["Ana", "#música", "Canales"]
        );
        assert_eq!(
            q("\u{2068}Ana (hoy)\u{2069} (\u{2068}Los de siempre\u{2069})"),
            ["Ana (hoy)", "Los de siempre", ""]
        );
        assert_eq!(q("\u{2068}Ana (hoy)\u{2069}"), ["Ana (hoy)", "Directo", ""]);
        assert_eq!(q("Ana (hoy)"), ["Ana (hoy)", "Directo", ""]);
        assert_eq!(q("Ana (#general, Texto)"), ["Ana", "#general", "Texto"]);
        assert_eq!(
            q("\u{2068}Ana\u{2069} (\u{2068}\"Dudas\"\u{2069}, \u{2068}ayuda\u{2069})"),
            ["Ana", "Dudas", "Hilo en ayuda"]
        );
        assert_eq!(q(""), ["", "Directo", ""]);
        assert_eq!(q("\u{2068}"), ["", "Directo", ""]);
        let w = App::de("zapzap", None).unwrap();
        assert_eq!(Quien::de(w, "Luis (casa)").autor, "Luis (casa)");
    }
}
