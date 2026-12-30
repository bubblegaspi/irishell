//! Lo que dice una notificación, partido en trozos con su estilo: las marcas de freedesktop y el formato de Discord.

use emojis::SkinTone;
use std::time::{SystemTime, UNIX_EPOCH};

/// Un trozo de texto que se escribe todo igual.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tramo {
    pub texto: String,
    pub e: Estilo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estilo {
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub codigo: bool,
    pub enlace: bool,
    pub mencion: bool,
    /// Un spoiler.
    pub oculto: bool,
    pub tenue: bool,
    pub titulo: bool,
}

/// Lo que pase de aquí no se mira, en caracteres.
const TOPE: usize = 4000;
/// Lo que se enseña de una dirección, en caracteres.
const LARGO_ENLACE: usize = 40;
/// Entre estos mete Discord los nombres de personas y de canales.
const AISLA: char = '\u{2068}';
const FIN_AISLA: char = '\u{2069}';

/// El cuerpo de una notificación cualquiera: las marcas de freedesktop (b, i, u, a, br, img).
pub fn normal(cuerpo: &str) -> Vec<Tramo> {
    let mut resto = cortar(cuerpo);
    let mut v = Vec::new();
    // Cuántas hay abiertas de cada: b, i, u y a.
    let mut n = [0usize; 4];
    while let Some(c) = resto.chars().next() {
        let e =
            Estilo { negrita: n[0] > 0, cursiva: n[1] > 0, subrayado: n[2] > 0, enlace: n[3] > 0, ..<_>::default() };
        if let Some((nombre, cierra, sigue)) = etiqueta(resto) {
            match ["b", "i", "u", "a"].iter().position(|x| *x == nombre) {
                Some(i) if cierra => n[i] = n[i].saturating_sub(1),
                Some(i) => n[i] += 1,
                None if nombre == "br" => poner(&mut v, '\n', e),
                None => {}
            }
            resto = sigue;
        } else {
            let (c, sigue) = entidad(resto).unwrap_or((c, saltar(resto, c.len_utf8())));
            poner(&mut v, c, e);
            resto = sigue;
        }
    }
    pulir(&v)
}

/// El de una de Discord: además, su formato de texto.
pub fn discord(cuerpo: &str) -> Vec<Tramo> {
    let mut resto = cortar(cuerpo);
    let mut texto = String::new();
    while let Some(c) = resto.chars().next() {
        let salto = etiqueta(resto).filter(|(nombre, ..)| *nombre == "br").map(|(.., sigue)| ('\n', sigue));
        let (c, sigue) = salto.or_else(|| entidad(resto)).unwrap_or((c, saltar(resto, c.len_utf8())));
        texto.extend(if matches!(c, AISLA | FIN_AISLA) { Some(c) } else { visible(c) });
        resto = sigue;
    }
    pulir(&Lector::nuevo(texto.trim()).leer())
}

/// Igual que `normal`, pero con las menciones (@algo) de los chats marcadas.
pub fn chat(cuerpo: &str) -> Vec<Tramo> {
    let mut v = Vec::new();
    let mut antes = None;
    for t in normal(cuerpo) {
        let mut resto = t.texto.as_str();
        while let Some(c) = resto.chars().next() {
            let n = if c == '@' { mencion(resto, antes) } else { None };
            let (trozo, sigue) = partir(resto, n.unwrap_or(c.len_utf8()));
            poner_texto(&mut v, trozo, Estilo { mencion: n.is_some(), ..t.e });
            (antes, resto) = (trozo.chars().last(), sigue);
        }
    }
    v
}

/// Sin formato y en una línea.
pub fn plano(t: &[Tramo]) -> String {
    en_linea(t).into_iter().map(|t| t.texto).collect()
}

/// En una línea: los saltos pasan a ser espacios. Lo demás queda igual.
pub fn en_linea(t: &[Tramo]) -> Vec<Tramo> {
    let mut v = Vec::new();
    let mut salto = false; // varios seguidos son un solo espacio
    for t in t {
        for c in t.texto.chars() {
            if c != '\n' {
                poner(&mut v, c, t.e);
            } else if !salto {
                poner(&mut v, ' ', t.e);
            }
            salto = c == '\n';
        }
    }
    v
}

/// Solo hay emojis (y espacios), y son pocos (de 1 a 6): se enseñan grandes.
pub fn solo_emojis(t: &[Tramo]) -> bool {
    let bandera = |c: &char| ('\u{1f1e6}'..='\u{1f1ff}').contains(c);
    // Lo que va pegado al anterior: uniones, variantes, tonos de piel, teclas y banderas de regiones.
    let pegado = |c: &char| matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{20e3}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}');
    let mut cs = t.iter().flat_map(|t| t.texto.chars()).peekable();
    let mut n = 0;
    while let Some(c) = cs.next() {
        if c.is_whitespace() {
            continue;
        }
        n += 1;
        if n > 6 {
            return false;
        }
        if bandera(&c) {
            cs.next_if(bandera);
            continue;
        }
        let mut uno = String::from(c);
        while let Some(c) = cs.next_if(|c| pegado(c) || uno.ends_with('\u{200d}')) {
            uno.push(c);
        }
        if emojis::get(&uno).or_else(|| emojis::get(&uno.replace('\u{fe0f}', ""))).is_none() {
            return false;
        }
    }
    n > 0
}

fn cortar(s: &str) -> &str {
    s.char_indices().nth(TOPE).map_or(s, |(i, _)| partir(s, i).0)
}

/// Como `split_at`, pero si no se puede partir ahí se queda todo delante.
fn partir(s: &str, n: usize) -> (&str, &str) {
    s.split_at_checked(n).unwrap_or((s, ""))
}

fn saltar(s: &str, n: usize) -> &str {
    partir(s, n).1
}

/// Lo que ocupan los primeros caracteres que cumplen algo, en bytes.
fn mientras(s: &str, cumple: impl Fn(char) -> bool) -> usize {
    s.find(|c| !cumple(c)).unwrap_or(s.len())
}

fn poner(v: &mut Vec<Tramo>, c: char, e: Estilo) {
    poner_texto(v, c.encode_utf8(&mut [0; 4]), e);
}

fn poner_texto(v: &mut Vec<Tramo>, s: &str, e: Estilo) {
    match v.last_mut() {
        Some(t) if t.e == e => t.texto.push_str(s),
        _ if s.is_empty() => {}
        _ => v.push(Tramo { texto: s.into(), e }),
    }
}

/// Ni caracteres de control ni los que cambian el sentido del texto. El tabulador es un espacio.
fn visible(c: char) -> Option<char> {
    match c {
        '\n' => Some(c),
        '\t' => Some(' '),
        '\u{2066}'..='\u{2069}' | '\u{202a}'..='\u{202e}' => None,
        _ => (!c.is_control()).then_some(c),
    }
}

/// Junta los trozos iguales y quita los espacios de los extremos y las líneas en blanco de más.
fn pulir(t: &[Tramo]) -> Vec<Tramo> {
    let mut v = Vec::new();
    // Los espacios no se ponen hasta que venga algo detrás.
    let mut huecos: Vec<(char, Estilo)> = Vec::new();
    for t in t {
        for c in t.texto.chars().filter_map(visible) {
            if c.is_whitespace() {
                huecos.push((c, t.e));
                continue;
            }
            if !v.is_empty() {
                // Si hay saltos, de los espacios solo cuentan los de detrás del último, que son la sangría.
                let sangria = huecos.iter().rposition(|h| h.0 == '\n').map_or(0, |i| i + 1);
                let saltos = huecos.iter().filter(|h| h.0 == '\n').take(2);
                for (c, e) in saltos.chain(huecos.iter().skip(sangria)) {
                    poner(&mut v, *c, *e);
                }
            }
            huecos.clear();
            poner(&mut v, c, t.e);
        }
    }
    v
}

/// Una marca de las que se entienden al principio de `s`: cuál es, si es la de cerrar y lo que va detrás.
fn etiqueta(s: &str) -> Option<(&'static str, bool, &str)> {
    let s = s.strip_prefix('<')?;
    let (s, cierra) = s.strip_prefix('/').map_or((s, false), |s| (s, true));
    let (nombre, s) = partir(s, mientras(s, |c| c.is_ascii_alphanumeric()));
    let nombre = ["b", "i", "u", "a", "br", "img"].into_iter().find(|n| nombre.eq_ignore_ascii_case(n))?;
    if !s.starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace()) {
        return None;
    }
    // El `>` de dentro de unas comillas no la acaba, salvo que no se cierren.
    let primero = s.find('>')?;
    let mut comillas = None;
    let fin = s.char_indices().find(|(_, c)| {
        match comillas {
            Some(q) if q == *c => comillas = None,
            None if matches!(c, '"' | '\'') => comillas = Some(*c),
            _ => {}
        }
        *c == '>' && comillas.is_none()
    });
    Some((nombre, cierra, saltar(s, fin.map_or(primero, |(i, _)| i) + 1)))
}

/// Un `&lt;` o parecido al principio de `s`, y lo que va detrás.
fn entidad(s: &str) -> Option<(char, &str)> {
    let (nombre, sigue) = s.strip_prefix('&')?.split_once(';')?;
    let c = match nombre {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => {
            let n = nombre.strip_prefix('#')?;
            let (n, base) = n.strip_prefix(['x', 'X']).map_or((n, 10), |n| (n, 16));
            // `from_str_radix` también admite un signo.
            let n = (!n.starts_with('+')).then_some(n)?;
            char::from_u32(u32::from_str_radix(n, base).ok()?)?
        }
    };
    Some((c, sigue))
}

/// Lo que ocupa la mención (`@nombre`, `#canal`) con la que empieza `s`, en bytes.
fn mencion(s: &str, antes: Option<char>) -> Option<usize> {
    if antes.is_some_and(|c| !c.is_whitespace() && !"(*_~|".contains(c)) {
        return None;
    }
    let nombre = saltar(s, 1);
    let nombre = partir(nombre, mientras(nombre, |c| c.is_alphanumeric() || "_.-".contains(c))).0;
    let nombre = nombre.trim_end_matches('.');
    let canal = s.starts_with('#');
    let vale = if canal { nombre.starts_with(char::is_alphabetic) } else { nombre.contains(char::is_alphanumeric) };
    vale.then_some(1 + nombre.len())
}

/// Lo que ocupa la dirección con la que empieza `s`, en bytes.
fn direccion(s: &str) -> Option<usize> {
    let sin = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"))?;
    if !sin.starts_with(char::is_alphanumeric) {
        return None;
    }
    // Acaba también donde puede cerrarse lo que la rodea.
    let acaba = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | ']' | '|' | '*' | AISLA | FIN_AISLA);
    let s = partir(s, mientras(s, |c| !acaba(c))).0;
    let mut s = s.split_once("~~").map_or(s, |(s, _)| s);
    let mut sobran = s.matches(')').count().saturating_sub(s.matches('(').count());
    while let Some(c) = s.chars().last().filter(|c| ".,:;!?'".contains(*c) || *c == ')' && sobran > 0) {
        sobran -= (c == ')') as usize;
        s = s.strip_suffix(c)?;
    }
    Some(s.len())
}

/// Cómo se enseña una dirección: el sitio y la ruta, o `GIF` si es uno.
fn corta(url: &str) -> String {
    let s = url.split_once("://").map_or(url, |(_, s)| s);
    let s = partir(s, mientras(s, |c| c != '?' && c != '#')).0;
    let (sitio, ruta) = partir(s, mientras(s, |c| c != '/'));
    // Lo de antes de una arroba no es el sitio, aunque lo parezca.
    let sitio = sitio.rsplit_once('@').map_or(sitio, |(_, s)| s).to_lowercase();
    let sitio = sitio.strip_prefix("www.").unwrap_or(&sitio);
    let ruta = ruta.trim_end_matches('/');
    let es = |d: &str| sitio.strip_suffix(d).is_some_and(|s| s.is_empty() || s.ends_with('.'));
    let discord = es("media.discordapp.net") || es("media.discordapp.com") || es("cdn.discordapp.com");
    if (es("tenor.com") || es("giphy.com")) && !ruta.is_empty() || discord && ruta.to_lowercase().ends_with(".gif") {
        return "GIF".into();
    }
    let todo = format!("{sitio}{ruta}");
    match todo.char_indices().nth(LARGO_ENLACE) {
        Some(_) => todo.chars().take(LARGO_ENLACE - 1).chain(['…']).collect(),
        None => todo,
    }
}

/// Los nombres de Discord que no son ni los de GitHub ni los de Unicode.
#[rustfmt::skip]
const DE_DISCORD: &[(&str, &str)] = &[
    ("slight_smile", "🙂"), ("slight_frown", "🙁"), ("upside_down", "🙃"), ("rolling_eyes", "🙄"), ("hugging", "🤗"),
    ("nerd", "🤓"), ("thermometer_face", "🤒"), ("head_bandage", "🤕"), ("zipper_mouth", "🤐"), ("money_mouth", "🤑"),
    ("frowning2", "☹️"), ("cowboy", "🤠"), ("clown", "🤡"), ("smiling_face_with_3_hearts", "🥰"), ("fox", "🦊"),
    ("lion_face", "🦁"), ("robot_face", "🤖"), ("call_me", "🤙"), ("vulcan", "🖖"), ("hand_splayed", "🖐️"),
    ("left_facing_fist", "🤛"), ("right_facing_fist", "🤜"), ("fingers_crossed", "🤞"), ("thumbup", "👍"),
    ("thumbdown", "👎"), ("person_raising_hand", "🙋"), ("skull_crossbones", "☠️"), ("snowman2", "☃️"),
    ("heart_exclamation", "❣️"), ("microphone2", "🎙️"), ("medal", "🏅"), ("military_medal", "🎖️"),
    ("first_place", "🥇"), ("second_place", "🥈"), ("third_place", "🥉"), ("desktop", "🖥️"),
    ("mouse_three_button", "🖱️"), ("mobile_phone", "📱"), ("tools", "🛠️"), ("hammer_pick", "⚒️"),
    ("calendar_spiral", "🗓️"), ("clock", "🕰️"), ("timer", "⏲️"), ("pen_ballpoint", "🖊️"), ("pen_fountain", "🖋️"),
    ("e_mail", "📧"), ("flag_white", "🏳️"), ("flag_black", "🏴"), ("map", "🗺️"), ("track_next", "⏭️"),
    ("track_previous", "⏮️"), ("play_pause", "⏯️"), ("ten", "🔟"), ("spy", "🕵️"), ("levitate", "🕴️"),
    ("eye_in_speech_bubble", "👁️‍🗨️"), ("speech_left", "🗨️"), ("anger_right", "🗯️"), ("film_frames", "🎞️"),
    ("projector", "📽️"), ("oil", "🛢️"), ("frame_photo", "🖼️"), ("compression", "🗜️"),
    ("satellite_orbital", "🛰️"), ("homes", "🏘️"), ("construction_site", "🏗️"), ("race_car", "🏎️"),
    ("cruise_ship", "🛳️"), ("motorboat", "🛥️"), ("airplane_small", "🛩️"), ("bellhop", "🛎️"), ("couch", "🛋️"),
    ("umbrella2", "☂️"), ("thunder_cloud_rain", "⛈️"), ("white_sun_small_cloud", "🌤️"),
    ("white_sun_cloud", "🌥️"), ("white_sun_rain_cloud", "🌦️"), ("cloud_rain", "🌧️"), ("cloud_snow", "🌨️"),
    ("cloud_lightning", "🌩️"), ("cloud_tornado", "🌪️"), ("wind_blowing_face", "🌬️"), ("champagne_glass", "🥂"),
    ("fork_knife_plate", "🍽️"), ("newspaper2", "🗞️"), ("golfer", "🏌️"), ("lifter", "🏋️"), ("wrestlers", "🤼"),
    ("beach", "🏖️"), ("island", "🏝️"), ("park", "🏞️"), ("salad", "🥗"), ("milk", "🥛"), ("whiskey", "🥃"),
    ("peace", "☮️"), ("scales", "⚖️"), ("atom", "⚛️"), ("joker", "🃏"), ("expecting_woman", "🤰"),
    ("dividers", "🗂️"), ("notepad_spiral", "🗒️"), ("cross", "✝️"), ("poo", "💩"),
];

/// El emoji de un nombre como `wave`, `wave_tone3` o `flag_cl`.
fn emoji(nombre: &str) -> Option<String> {
    let letra = |c: char| char::from_u32(0x1f1e6 + (c as u32).checked_sub('a' as u32).filter(|n| *n < 26)?);
    if let Some(l) = nombre.strip_prefix("regional_indicator_") {
        return letra(l.parse().ok()?).map(String::from);
    }
    if let Some((base, n)) = nombre.rsplit_once("_tone") {
        return con_tono(&emoji(base)?, n);
    }
    if let Some((_, e)) = DE_DISCORD.iter().find(|(n, _)| *n == nombre) {
        return Some((*e).into());
    }
    let bandera = || emojis::get(&nombre.strip_prefix("flag_")?.chars().map(letra).collect::<Option<String>>()?);
    // Muchos se llaman como en Unicode: `face_with_monocle`.
    let igual = |n: &str| {
        let n = n.bytes().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { b'_' });
        n.eq(nombre.bytes())
    };
    let unicode = || emojis::iter().find(|e| e.name().len() == nombre.len() && igual(e.name()));
    emojis::get_by_shortcode(nombre).or_else(bandera).or_else(unicode).map(|e| e.as_str().into())
}

/// Los tonos de Discord van del 1, el más claro, al 5. Si no tiene ese, queda como estaba.
fn con_tono(emoji: &str, n: &str) -> Option<String> {
    let tono = match n {
        "1" => SkinTone::Light,
        "2" => SkinTone::MediumLight,
        "3" => SkinTone::Medium,
        "4" => SkinTone::MediumDark,
        "5" => SkinTone::Dark,
        _ => return None,
    };
    let otro = emojis::get(emoji).and_then(|e| e.with_skin_tone(tono));
    Some(otro.map_or(emoji, |e| e.as_str()).into())
}

/// Lo que dice un `<t:segundos:forma>`, en la hora de aquí.
fn fecha(segundos: i64, forma: &str) -> Option<String> {
    let ahora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // Los límites de Discord: fuera de ellos no es una fecha.
    (segundos.unsigned_abs() <= 8_640_000_000_000).then(|| fecha_en(segundos, ahora, desfase(segundos), forma))
}

/// Lo que va aquí adelantada la hora a la de UTC en ese momento, en segundos.
fn desfase(segundos: i64) -> i64 {
    // SAFETY: `tm` son números y un puntero que puede ser nulo, así que vale a ceros, y `localtime_r` solo escribe ahí.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&segundos, &mut tm).is_null() { 0 } else { tm.tm_gmtoff }
    }
}

fn fecha_en(segundos: i64, ahora: i64, desfase: i64, forma: &str) -> String {
    if forma == "R" {
        let s = (segundos - ahora).abs();
        let (min, h, d) = ((s + 30) / 60, (s + 1800) / 3600, (s + 43_200) / 86_400);
        let varios = |n: i64, uno: &str, mas: &str| format!("{n} {}", if n == 1 { uno } else { mas });
        let cuanto = match () {
            _ if s < 60 => format!("{s} s"),
            _ if min < 60 => format!("{min} min"),
            _ if h < 24 => format!("{h} h"),
            _ if d < 30 => varios(d, "día", "días"),
            _ if d < 365 => varios((d / 30).min(11), "mes", "meses"),
            _ => varios(d / 365, "año", "años"),
        };
        return if segundos > ahora { format!("en {cuanto}") } else { format!("hace {cuanto}") };
    }
    let aqui = segundos + desfase;
    let (dia, seg) = (aqui.div_euclid(86_400), aqui.rem_euclid(86_400));
    let hora = format!("{:02}:{:02}", seg / 3600, seg / 60 % 60);
    if forma.eq_ignore_ascii_case("t") {
        return hora;
    }
    // Del número de día al día y el mes, con los años empezando en marzo (`civil_from_days`, de Howard Hinnant).
    const MESES: [&str; 12] = ["mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic", "ene", "feb"];
    let dia = (dia + 719_468).rem_euclid(146_097);
    let anno = (dia - dia / 1460 + dia / 36_524 - dia / 146_096) / 365;
    let dia = dia - (365 * anno + anno / 4 - anno / 100);
    let mes = (5 * dia + 2) / 153;
    format!("{} {}, {hora}", dia - (153 * mes + 2) / 5 + 1, MESES.get(mes as usize).unwrap_or(&""))
}

/// Las que se abren y se cierran.
#[derive(Clone, Copy, PartialEq)]
enum Marca {
    Negrita,
    Estrella,
    Subrayado,
    Guion,
    Tachado,
    Oculto,
    Corchete,
}

impl Marca {
    fn texto(self) -> &'static str {
        match self {
            Self::Negrita => "**",
            Self::Estrella => "*",
            Self::Subrayado => "__",
            Self::Guion => "_",
            Self::Tachado => "~~",
            Self::Oculto => "||",
            Self::Corchete => "[",
        }
    }

    fn aplicar(self, e: &mut Estilo) {
        match self {
            Self::Negrita => e.negrita = true,
            Self::Estrella | Self::Guion => e.cursiva = true,
            Self::Subrayado => e.subrayado = true,
            Self::Tachado => e.tachado = true,
            Self::Oculto => e.oculto = true,
            Self::Corchete => e.enlace = true,
        }
    }
}

/// Lee el texto de Discord de una pasada. Una marca que se abre se escribe tal cual en un trozo suyo; si luego se
/// cierra, ese trozo se vacía y lo que va detrás toma su estilo. Las que no se cierran ya están escritas.
///
/// Los métodos que devuelven `None` no han leído nada: lo que hay ahí es texto.
struct Lector<'a> {
    resto: &'a str,
    antes: Option<char>,
    v: Vec<Tramo>,
    /// Las abiertas y el trozo de cada una, de fuera adentro.
    abiertas: Vec<(Marca, usize)>,
    /// El último trozo es de una marca: lo siguiente va en otro.
    aparte: bool,
    /// Lo que le toca a toda la línea.
    linea: Estilo,
    empieza_linea: bool,
    /// Ha salido un `>>>`: cita hasta el final.
    cita: bool,
    /// Lo de justo antes era un emoji con nombre.
    tras_emoji: bool,
}

impl<'a> Lector<'a> {
    fn nuevo(resto: &'a str) -> Self {
        Self {
            resto,
            antes: None,
            v: Vec::new(),
            abiertas: Vec::new(),
            aparte: false,
            linea: Estilo::default(),
            empieza_linea: true,
            cita: false,
            tras_emoji: false,
        }
    }

    fn leer(mut self) -> Vec<Tramo> {
        while let Some(c) = self.resto.chars().next() {
            if std::mem::take(&mut self.empieza_linea) {
                self.principio();
                continue;
            }
            let tras_emoji = std::mem::take(&mut self.tras_emoji);
            let hecho = match c {
                '\\' => self.escape(),
                '`' => self.codigo(),
                '*' => self.enfasis(c, Marca::Negrita, Marca::Estrella),
                '_' => self.enfasis(c, Marca::Subrayado, Marca::Guion),
                '~' => self.doble(Marca::Tachado),
                '|' => self.doble(Marca::Oculto),
                '[' => self.corchete(),
                ']' => self.enlace(),
                '<' => self.angulo(),
                'h' => self.direccion(),
                '@' | '#' => self.mencion(),
                ':' => self.emoji(tras_emoji),
                AISLA | FIN_AISLA => self.aislado(tras_emoji),
                _ => None,
            };
            if c == '\n' {
                self.empieza_linea = true;
                self.linea = Estilo { tenue: self.cita, ..<_>::default() };
            }
            if hecho.is_none() {
                let s = self.comer(c.len_utf8());
                self.poner(s, self.linea);
            }
        }
        self.v
    }

    fn comer(&mut self, n: usize) -> &'a str {
        let (a, b) = partir(self.resto, n);
        self.antes = a.chars().last().or(self.antes);
        self.resto = b;
        a
    }

    fn poner(&mut self, s: &str, e: Estilo) {
        if std::mem::take(&mut self.aparte) {
            self.v.push(Tramo { texto: s.into(), e });
        } else {
            poner_texto(&mut self.v, s, e);
        }
    }

    fn abrir(&mut self, m: Marca) {
        self.abiertas.push((m, self.v.len()));
        self.v.push(Tramo { texto: m.texto().into(), e: self.linea });
        self.aparte = true;
    }

    /// Dónde está en `abiertas` la última de esas.
    fn abierta(&self, m: Marca) -> Option<usize> {
        self.abiertas.iter().rposition(|a| a.0 == m)
    }

    /// Las que se abrieron dentro y siguen abiertas se quedan en texto.
    fn cerrar(&mut self, i: usize) {
        let Some(&(m, trozo)) = self.abiertas.get(i) else { return };
        self.abiertas.truncate(i);
        self.aparte = false;
        let mut suyos = self.v.iter_mut().skip(trozo);
        if let Some(t) = suyos.next() {
            t.texto.clear();
        }
        suyos.for_each(|t| m.aplicar(&mut t.e));
    }

    /// Lo que solo vale al empezar la línea: citas, títulos, letra pequeña y listas.
    fn principio(&mut self) {
        if !self.cita {
            self.cita = self.resto.starts_with(">>> ");
            if self.cita || self.resto.starts_with("> ") {
                self.comer(if self.cita { 4 } else { 2 });
                self.linea.tenue = true;
            }
        }
        if let Some(m) = ["# ", "## ", "### "].iter().find(|m| self.resto.starts_with(**m)) {
            self.comer(m.len());
            self.linea.titulo = true;
        } else if self.resto.starts_with("-# ") {
            self.comer(3);
            self.linea.tenue = true;
        } else {
            let sangria = mientras(self.resto, |c| c == ' ');
            let lista = saltar(self.resto, sangria);
            if lista.starts_with("- ") || lista.starts_with("* ") {
                let s = self.comer(sangria);
                self.comer(2);
                self.poner(s, self.linea);
                self.poner("• ", self.linea);
            }
        }
    }

    /// Lo que Discord ya ha resuelto. Los nombres pueden llevar espacios: `@Ana María`, `#"nombre de hilo"`.
    fn aislado(&mut self, tras_emoji: bool) -> Option<()> {
        let nombre = self.resto.strip_prefix(AISLA).and_then(|s| s.split_once(FIN_AISLA)).map(|(s, _)| s);
        let nombre = nombre.filter(|s| {
            let es = s.strip_prefix(['@', '#']).is_some_and(|n| n.starts_with(|c: char| !c.is_whitespace()));
            es && !s.contains(['\n', AISLA])
        });
        if let Some(s) = nombre {
            let e = Estilo { mencion: true, ..self.linea };
            match s.strip_prefix("#\"").and_then(|s| s.strip_suffix('"')) {
                Some(hilo) => self.poner(&format!("#{hilo}"), e),
                None => self.poner(s, e),
            }
            self.comer(s.len() + AISLA.len_utf8() + FIN_AISLA.len_utf8());
        } else {
            // Como si no estuviera.
            self.resto = saltar(self.resto, AISLA.len_utf8());
            self.empieza_linea = self.antes.is_none_or(|c| c == '\n');
            self.tras_emoji = tras_emoji;
        }
        Some(())
    }

    fn escape(&mut self) -> Option<()> {
        let c = self.resto.chars().nth(1).filter(|c| !c.is_alphanumeric() && !c.is_whitespace())?;
        self.comer(1);
        let s = self.comer(c.len_utf8());
        self.poner(s, self.linea);
        Some(())
    }

    fn codigo(&mut self) -> Option<()> {
        let e = Estilo { codigo: true, ..self.linea };
        let n = mientras(self.resto, |c| c == '`');
        if n >= 3
            && let Some((dentro, sigue)) = saltar(self.resto, 3).split_once("```")
            && !dentro.trim().is_empty()
        {
            let idioma = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || "_+-.#".contains(c));
            let sin = dentro.split_once('\n').filter(|(l, s)| idioma(l) && !s.trim().is_empty()).map(|(_, s)| s);
            // Va en sus propias líneas.
            if self.antes.is_some_and(|c| c != '\n') {
                self.poner("\n", self.linea);
            }
            self.poner(sin.unwrap_or(dentro).trim_matches('\n'), e);
            let sigue = sigue.trim_start_matches(FIN_AISLA);
            if !sigue.is_empty() && !sigue.starts_with('\n') {
                self.poner("\n", self.linea);
            }
            self.comer(dentro.len() + 6);
            return Some(());
        }
        // Se cierra con otras tantas: ni más ni menos.
        let mut fin = n;
        while let Some(i) = saltar(self.resto, fin).find('`') {
            let otras = mientras(saltar(self.resto, fin + i), |c| c == '`');
            if otras == n {
                self.comer(n);
                let dentro = self.comer(fin + i - n);
                self.comer(n);
                let limpio = dentro.trim();
                self.poner(if limpio.is_empty() { dentro } else { limpio }, e);
                return Some(());
            }
            fin += i + otras;
        }
        let s = self.comer(n);
        self.poner(s, self.linea);
        Some(())
    }

    /// Unas cuantas `*` o `_` seguidas: primero cierran lo que puedan y con las que queden se abre.
    fn enfasis(&mut self, c: char, doble: Marca, simple: Marca) -> Option<()> {
        let antes = self.antes;
        let todas = self.comer(mientras(self.resto, |x| x == c));
        let sigue = self.resto.chars().next();
        // El `_` de dentro de una palabra no cuenta, ni el que tiene un espacio por el lado de dentro.
        let suelta = |x: Option<char>| c == '*' || !x.is_some_and(char::is_alphanumeric);
        let pegada = |x: Option<char>| x.is_some_and(|x| !x.is_whitespace());
        let cierra = pegada(antes) && suelta(sigue);
        let mut n = todas.len();
        loop {
            match (self.abierta(doble), self.abierta(simple)) {
                (Some(d), s) if n >= 2 && (n == 2 || !cierra || s.is_none_or(|s| s < d)) => {
                    self.cerrar(d);
                    n -= 2;
                }
                (_, Some(s)) if cierra && n > 0 && n != 2 => {
                    self.cerrar(s);
                    n -= 1;
                }
                _ => break,
            }
        }
        if n >= 2 {
            self.abrir(doble);
            n -= 2;
        }
        if n >= 1 && pegada(sigue) && suelta(antes) {
            self.abrir(simple);
            n -= 1;
        }
        if n > 0 {
            self.poner(partir(todas, n).0, self.linea);
        }
        Some(())
    }

    fn doble(&mut self, m: Marca) -> Option<()> {
        if !self.resto.starts_with(m.texto()) {
            return None;
        }
        match self.abierta(m) {
            // Sin nada dentro no es nada.
            Some(i) if self.aparte && i + 1 == self.abiertas.len() => return None,
            Some(i) => self.cerrar(i),
            None => self.abrir(m),
        }
        self.comer(2);
        Some(())
    }

    fn corchete(&mut self) -> Option<()> {
        self.abrir(Marca::Corchete);
        self.comer(1);
        Some(())
    }

    /// El `](https://…)` que acaba un enlace. Lo que se lee es lo de dentro de los corchetes.
    fn enlace(&mut self) -> Option<()> {
        let i = self.abierta(Marca::Corchete)?;
        let vacio = self.aparte && i + 1 == self.abiertas.len();
        let url = self.resto.strip_prefix("](").filter(|s| {
            let s = s.trim_start_matches('<');
            !vacio && ["https://", "http://", "discord://", "mailto:"].iter().any(|p| s.starts_with(p))
        });
        // Los paréntesis de la propia dirección van por parejas.
        let mut dentro = 0;
        let fin = url.and_then(|s| {
            s.char_indices().take_while(|(_, c)| *c != '\n').find(|(_, c)| {
                dentro += (*c == '(') as i32 - (*c == ')') as i32;
                dentro < 0
            })
        });
        let Some((fin, _)) = fin else {
            // Era un corchete cualquiera: el que lo abrió ya no espera a nadie.
            self.abiertas.remove(i);
            return None;
        };
        self.cerrar(i);
        self.comer(fin + 3);
        Some(())
    }

    /// Lo que Discord escribe entre `<` y `>`: direcciones, menciones, órdenes, emojis, fechas…
    fn angulo(&mut self) -> Option<()> {
        let dentro = self.resto.strip_prefix('<')?.split_once('>')?.0;
        if dentro.contains(['<', '\n']) {
            return None;
        }
        let id = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
        let mencion = Estilo { mencion: true, ..self.linea };
        let tenue = Estilo { tenue: true, ..self.linea };
        let (tipo, sigue) = dentro.split_once(':').unwrap_or((dentro, ""));
        let (texto, e) = match tipo {
            "http" | "https" if sigue.starts_with("//") => (corta(dentro), Estilo { enlace: true, ..self.linea }),
            // Lo que tapaba no llega.
            "spoiler" if tipo == dentro => ("texto oculto".into(), Estilo { codigo: true, ..tenue }),
            "sound" if sigue.split_once(':').is_some_and(|(a, b)| id(a) && id(b)) => ("sonido".into(), tenue),
            "id" if ["guide", "customize", "browse"].contains(&sigue) => ("#canal".into(), mencion),
            "t" => {
                let (s, forma) = sigue.split_once(':').unwrap_or((sigue, "f"));
                if !["t", "T", "d", "D", "f", "F", "s", "S", "R"].contains(&forma) {
                    return None;
                }
                (fecha(s.parse().ok()?, forma)?, self.linea)
            }
            "" | "a" => {
                let nombre = sigue.split_once(':').filter(|(s, n)| !s.is_empty() && id(n))?.0;
                (format!(":{nombre}:"), tenue)
            }
            _ if tipo.starts_with('/') => {
                let orden = dentro.rsplit_once(':').filter(|(_, n)| id(n))?.0;
                (orden.into(), Estilo { codigo: true, ..self.linea })
            }
            _ => {
                let (que, n) = partir(dentro, mientras(dentro, |c| !c.is_ascii_digit()));
                let que = match que {
                    "@" | "@!" => "@alguien",
                    "@&" => "@rol",
                    "#" => "#canal",
                    _ => return None,
                };
                (id(n).then(|| que.into())?, mencion)
            }
        };
        self.comer(dentro.len() + 2);
        self.poner(&texto, e);
        Some(())
    }

    /// Lo que ocupa sin los `_` del final, si son los que cierran lo que lo rodea.
    fn sin_guiones(&self, n: usize) -> usize {
        let abierta = self.abiertas.iter().any(|a| matches!(a.0, Marca::Guion | Marca::Subrayado));
        if abierta { partir(self.resto, n).0.trim_end_matches('_').len() } else { n }
    }

    fn direccion(&mut self) -> Option<()> {
        let n = self.sin_guiones(direccion(self.resto)?);
        let url = self.comer(n);
        self.poner(&corta(url), Estilo { enlace: true, ..self.linea });
        Some(())
    }

    fn mencion(&mut self) -> Option<()> {
        let n = self.sin_guiones(mencion(self.resto, self.antes)?);
        let s = self.comer(n);
        self.poner(s, Estilo { mencion: true, ..self.linea });
        Some(())
    }

    /// `:nombre:`. Si no se conoce, será uno del servidor.
    fn emoji(&mut self, tras_emoji: bool) -> Option<()> {
        // Ni `12:30:45` ni `std::fmt::Write`.
        if !tras_emoji && self.antes.is_some_and(|c| c.is_alphanumeric() || c == ':') {
            return None;
        }
        let nombre = |s: &'a str| {
            let s = s.strip_prefix(':')?;
            let (n, sigue) = partir(s, mientras(s, |c| c.is_ascii_alphanumeric() || "_+-~".contains(c)));
            (sigue.starts_with(':') && (1..=64).contains(&n.len())).then_some(n)
        };
        let n = nombre(self.resto)?;
        if let Some(s) = emoji(n) {
            self.comer(n.len() + 2);
            // El tono de piel va detrás, como si fuera otro: `:wave::skin-tone-2:`.
            let tono = nombre(self.resto).and_then(|t| Some((t, con_tono(&s, t.strip_prefix("skin-tone-")?)?)));
            if let Some((t, _)) = tono {
                self.comer(t.len() + 2);
            }
            self.poner(&tono.map_or(s, |(_, s)| s), self.linea);
        } else if n.len() > 1 && n.contains(|c: char| c.is_ascii_alphabetic()) {
            let s = self.comer(n.len() + 2);
            self.poner(s, Estilo { tenue: true, ..self.linea });
        } else {
            return None;
        }
        self.tras_emoji = true;
        Some(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::{Duration, Instant};

    /// Cada trozo con las iniciales de su estilo delante: `n` negrita, `c` cursiva, `s` subrayado, `t` tachado,
    /// `k` código, `e` enlace, `m` mención, `o` oculto, `g` tenue (gris) y `T` título.
    fn ver(v: &[Tramo]) -> String {
        let uno = |t: &Tramo| {
            let e = t.e;
            let si = [
                (e.negrita, 'n'),
                (e.cursiva, 'c'),
                (e.subrayado, 's'),
                (e.tachado, 't'),
                (e.codigo, 'k'),
                (e.enlace, 'e'),
                (e.mencion, 'm'),
                (e.oculto, 'o'),
                (e.tenue, 'g'),
                (e.titulo, 'T'),
            ];
            let letras: String = si.iter().filter(|x| x.0).map(|x| x.1).collect();
            if letras.is_empty() { t.texto.clone() } else { format!("{letras}{{{}}}", t.texto) }
        };
        v.iter().map(uno).collect()
    }

    fn d(s: &str) -> String {
        ver(&discord(s))
    }

    fn n(s: &str) -> String {
        ver(&normal(s))
    }

    #[test]
    fn marcas_de_freedesktop() {
        assert_eq!(n("a <b>b <i>c</i></b> <U class='x'>d</U>"), "a n{b }nc{c} s{d}");
        assert_eq!(n("<a href=\"https://x.cl/?a>b\">aquí</a> y <img src='a' alt='b > c'/>ya"), "e{aquí} y ya");
        assert_eq!(n("a<br>b<BR/>c<br />d\ne"), "a\nb\nc\nd\ne");
        assert_eq!(n("<b><b>a</b>b</b>c</b><i>d"), "n{ab}cc{d}");
        assert_eq!(n("a <3 b < c <p>d</p> <blink> <b"), "a <3 b < c <p>d</p> <blink> <b");
        assert_eq!(n("<b x=\"a>b"), "n{b}"); // unas comillas sin cerrar
        assert_eq!(normal("<b></b> <i> </i>"), []);
        assert_eq!(normal("<b>a</b><b>b</b>").len(), 1);
    }

    #[test]
    fn entidades() {
        assert_eq!(n("&lt;b&gt; &amp;lt; &quot;&apos;&#39;&#x1F44B;&#X41;"), "<b> &lt; \"''👋A");
        assert_eq!(n("a&nbsp;b"), "a\u{a0}b");
        let raras = "a & b &x; &ntilde; &; &#; &#x; &#+65; &#xD800; &#99999999999; &lt";
        assert_eq!(n(raras), raras);
        assert_eq!(n("a&#x202e;&#7;&#0;b"), "ab");
    }

    #[test]
    fn limpia_los_espacios_y_lo_que_no_se_ve() {
        assert_eq!(n("  \n a \n \n\n\n  b  \r\nc \n "), "a\n\n  b\nc");
        assert_eq!(n("<br><b> a</b><br><br><br>b"), "n{a}\n\nb");
        assert_eq!(n("\u{2068}a\u{2069}\u{202e}b\u{7}\tc\u{85}"), "ab c");
        assert_eq!(d("&lt;br&gt;<br> <br><br>x<br>"), "<br>\n\nx");
        assert_eq!(n(" \n"), "");
        assert_eq!(n("**a** :wave: `b`"), "**a** :wave: `b`");
    }

    #[test]
    fn enfasis() {
        assert_eq!(d("**a** *b* _c_ __d__ ***e*** ~~f~~ ||g||"), "n{a} c{b} c{c} s{d} nc{e} t{f} o{g}");
        assert_eq!(d("**a *b* __c__** ___d___ *a **b***"), "n{a }nc{b}n{ }ns{c} cs{d} c{a }nc{b}");
        assert_eq!(d("snake_case_name _snake_case_ 2 * 3 * 4 5*6"), "snake_case_name c{snake_case} 2 * 3 * 4 5*6");
        assert_eq!(d("**a** b **c *d ||e ~~f __g"), "n{a} b **c *d ||e ~~f __g");
        assert_eq!(d("**a *b** c* ||d **e|| f**"), "n{a *b} c* o{d **e} f**");
        for nada in ["****", "a ** b", "||", "||||", "~ ~~~~", "* a *", "_ a _"] {
            assert_eq!(d(&format!("x {nada}")), format!("x {nada}"));
        }
        assert_eq!(d("||||x||"), "o{||x}");
        assert_eq!(d("**a<br>b**"), "n{a\nb}");
        assert_eq!(d(r"\*a\* \_b\_ \`c\` \\ \a ¯\\\_(ツ)\_/¯"), r"*a* _b_ `c` \ \a ¯\_(ツ)_/¯");
        assert_eq!(d(r"\"), r"\");
    }

    #[test]
    fn codigo() {
        assert_eq!(d("`a **b** &lt;@1&gt; :wave:` ``c ` d``"), "k{a **b** <@1> :wave:} k{c ` d}");
        assert_eq!(d("a ` b `` c"), "a ` b `` c");
        assert_eq!(d("**`a`** ||`b`||"), "nk{a} ko{b}");
        assert_eq!(d("mira:```rust\nlet a = *b*;\n\n  c\n```ya"), "mira:\nk{let a = *b*;\n\n  c}\nya");
        assert_eq!(d("```hola```"), "k{hola}");
        assert_eq!(d("```dos palabras\nb```"), "k{dos palabras\nb}");
        assert_eq!(d("```\na\n```\nb"), "k{a}\nb");
        assert_eq!(d("```a"), "```a");
        assert_eq!(d("``````"), "``````");
    }

    #[test]
    fn enlaces() {
        assert_eq!(d("[a](https://x.cl) [**b** c](&lt;https://x.cl/a_(b)&gt;)."), "e{a} ne{b}e{ c}.");
        assert_eq!(d("**[a](https://x.cl/a_(b))** [z [y] x](http://x.cl \"título\")"), "ne{a} e{z [y] x}");
        assert_eq!(d("[a] (b) [c](d) [](https://x.cl) [x] [y](https://x.cl)"), "[a] (b) [c](d) [](e{x.cl}) [x] e{y}");
        assert_eq!(d("ve a https://www.x.cl/a/?b=c#d."), "ve a e{x.cl/a}.");
        assert_eq!(d("(https://x.cl/a_(b)), &lt;https://x.cl/c&gt;!"), "(e{x.cl/a_(b)}), e{x.cl/c}!");
        assert_eq!(d("**https://x.cl** ||https://x.cl/a|| _https://x.cl/b_c_"), "ne{x.cl} eo{x.cl/a} ce{x.cl/b_c}");
        assert_eq!(d("https:// http://) https"), "https:// http://) https");
        assert_eq!(d("https://google.com@malo.cl/a"), "e{malo.cl/a}");
        let largo = corta(&format!("https://x.cl/{}", "ñ".repeat(90)));
        assert!(largo.chars().count() == 40 && largo.ends_with("ñ…"));
    }

    #[test]
    fn los_gifs() {
        for g in [
            "https://tenor.com/view/gato-123",
            "https://media.giphy.com/media/a/b.gif",
            "https://cdn.discordapp.com/attachments/1/2/a.gif?ex=1",
            "https://media.discordapp.net/a.GIF",
        ] {
            assert_eq!(d(g), "e{GIF}", "{g}");
        }
        assert_eq!(d("https://cdn.discordapp.com/a.png"), "e{cdn.discordapp.com/a.png}");
        assert_eq!(d("https://notenor.com/a"), "e{notenor.com/a}");
    }

    #[test]
    fn lo_que_va_entre_angulos() {
        assert_eq!(d("&lt;@1&gt; <@!2> <@&amp;3> <#4>"), "m{@alguien} m{@alguien} m{@rol} m{#canal}");
        assert_eq!(d("**&lt;@1&gt;** </play cola:5>"), "nm{@alguien} k{/play cola}");
        assert_eq!(d("<:kekw:1><a:bai_la:2>"), "g{:kekw::bai_la:}");
        assert_eq!(d("<spoiler> &lt;spoiler&gt;"), "kg{texto oculto} kg{texto oculto}");
        assert_eq!(d("<sound:12:34> <id:guide> <id:browse> <id:customize>"), "g{sonido} m{#canal} m{#canal} m{#canal}");
        let nada = "<@> <@a> <#> <:1:> </a> <t:a> <t:1:x> <t:99999999999999999> <id:x> <sound:1> <hola> <> <";
        assert_eq!(d(nada), nada);
    }

    #[test]
    fn lo_que_discord_ya_ha_resuelto() {
        assert_eq!(d("hola \u{2068}@Ana María (ella)\u{2069}, mira"), "hola m{@Ana María (ella)}, mira");
        assert_eq!(d("\u{2068}#general\u{2069} \u{2068}#\"un hilo\"\u{2069}"), "m{#general} m{#un hilo}");
        assert_eq!(d("**\u{2068}@Ana M\u{2069}** _\u{2068}@Eva_\u{2069}_"), "nm{@Ana M} cm{@Eva_}");
        assert_eq!(d("\u{2068}`a`\u{2069} \u{2068}**b**\u{2069}\u{2068}:wave:\u{2069}"), "k{a} n{b}👋");
        assert_eq!(d("a\n\u{2068}```rs\nb\n```\u{2069}\nc"), "a\nk{b}\nc");
        assert_eq!(
            d("\u{2068}&lt;@1&gt;\u{2069} \u{2068}<@&5>\u{2069} \u{2068}<#1>\u{2069}"),
            "m{@alguien} m{@rol} m{#canal}"
        );
        assert_eq!(d("\u{2068}https://x.cl/a\u{2069} \u{2068}<spoiler>\u{2069}"), "e{x.cl/a} kg{texto oculto}");
        assert_eq!(d("\u{2068}# a\u{2069}"), "T{a}");
        // Sin pareja, o con algo que no es un nombre.
        assert_eq!(d("\u{2069}a \u{2068}@b c \u{2068}@d e\u{2069} \u{2068}@"), "a m{@b} c m{@d e} @");
        assert_eq!(d("\u{2068}\u{2069}\u{2068}"), "");
        assert_eq!(ver(&chat("\u{2068}@Ana María\u{2069}")), "m{@Ana} María");
    }

    #[test]
    fn menciones() {
        assert_eq!(
            d("@everyone y (@here) @ana.b-c_1. #general-ñ"),
            "m{@everyone} y (m{@here}) m{@ana.b-c_1}. m{#general-ñ}"
        );
        assert_eq!(d("**@ana** _@eva_ a@b.cl @ @. #1 a#b"), "nm{@ana} cm{@eva} a@b.cl @ @. #1 a#b");
        assert_eq!(
            ver(&chat("<b>@ana</b> hola @José, a@b.cl #x &#64;eva")),
            "nm{@ana} hola m{@José}, a@b.cl #x m{@eva}"
        );
        assert_eq!(ver(&chat("a<b>@b</b>")), "an{@b}");
        assert_eq!(n("@ana"), "@ana");
    }

    #[test]
    fn emojis_con_nombre() {
        for (nombre, e) in [
            ("wave", "👋"),
            ("thinking", "🤔"),
            ("slight_smile", "🙂"),
            ("upside_down", "🙃"),
            ("rofl", "🤣"),
            ("skull", "💀"),
            ("joy_cat", "😹"),
            ("face_with_monocle", "🧐"),
            ("person_shrugging", "🤷"),
            ("regional_indicator_a", "🇦"),
            ("flag_cl", "🇨🇱"),
            ("+1", "👍"),
            ("100", "💯"),
            ("wave_tone3", "👋🏽"),
            ("wave::skin-tone-2", "👋🏼"),
            ("fire::skin-tone-2", "🔥"),
            ("thumbup_tone5", "👍🏿"),
        ] {
            assert_eq!(d(&format!(":{nombre}:")), e, "{nombre}");
        }
        assert_eq!(d("a :kekw: :kekw~1::wave::fire:b"), "a g{:kekw:} g{:kekw~1:}👋🔥b");
        let nada = "12:30:45 a:b:c std::fmt::Write :30:45: : :: ::: :a b:";
        assert_eq!(d(nada), nada);
        assert_eq!(
            d(":flag_xx: :regional_indicator_ñ: :skin-tone-2:"),
            "g{:flag_xx:} :regional_indicator_ñ: g{:skin-tone-2:}"
        );
    }

    #[test]
    fn la_tabla_de_discord_esta_bien() {
        for (i, (nombre, e)) in DE_DISCORD.iter().enumerate() {
            assert_eq!(emojis::get(e).map(|x| x.as_str()), Some(*e), "{nombre}");
            assert!(emojis::get_by_shortcode(nombre).is_none(), "{nombre} sobra");
            assert!(DE_DISCORD.iter().skip(i + 1).all(|x| x.0 != *nombre), "{nombre} está dos veces");
        }
    }

    #[test]
    fn principios_de_linea() {
        assert_eq!(d("# a **b**\nc\n### d"), "T{a }nT{b}\nc\nT{d}");
        assert_eq!(d("-# a\n- b\n* c\n  - d\n-e\n#f"), "g{a}\n• b\n• c\n  • d\n-e\nm{#f}");
        assert_eq!(d("&gt; a\nb\n&gt; - c"), "g{a}\nb\ng{• c}");
        assert_eq!(d("a\n&gt;&gt;&gt; b\n# c\nd"), "a\ng{b\n}gT{c}g{\nd}");
        assert_eq!(d("a # b - c > d"), "a # b - c > d");
        assert_eq!(d("- @ana"), "• m{@ana}");
    }

    #[test]
    fn fechas() {
        let s = 1_767_042_300; // 29 de diciembre de 2025, 21:05 UTC
        let f = |forma: &str| fecha_en(s, 0, 0, forma);
        assert_eq!((f("f").as_str(), f("t").as_str(), f("T").as_str()), ("29 dic, 21:05", "21:05", "21:05"));
        assert_eq!(fecha_en(s, 0, 3 * 3600, "D"), "30 dic, 00:05");
        assert_eq!(fecha_en(0, 0, -3600, "f"), "31 dic, 23:00");
        assert_eq!(fecha_en(951_782_400, 0, 0, "f"), "29 feb, 00:00");
        assert_eq!(fecha_en(951_868_800, 0, 0, "f"), "1 mar, 00:00");
        let hora = 3600;
        for (dif, dice) in [
            (0, "hace 0 s"),
            (-30, "hace 30 s"),
            (-300, "hace 5 min"),
            (2 * hora, "en 2 h"),
            (2 * hora - 1, "en 2 h"),
            (-24 * hora, "hace 1 día"),
            (-72 * hora, "hace 3 días"),
            (31 * 24 * hora, "en 1 mes"),
            (364 * 24 * hora, "en 11 meses"),
            (-800 * 24 * hora, "hace 2 años"),
        ] {
            assert_eq!(fecha_en(s + dif, s, 0, "R"), dice);
        }
        assert_eq!(d("<t:0:R>").split(' ').next(), Some("hace"));
        assert!(d("&lt;t:1767042300&gt;").contains(" dic, ") && d("<t:-8640000000000:F>").contains(':'));
        assert!(desfase(s).abs() <= 14 * hora);
    }

    #[test]
    fn en_una_linea() {
        let v = discord("**a<br>b**<br><br>- `c`");
        assert_eq!(ver(&en_linea(&v)), "n{a b} • k{c}");
        assert_eq!(plano(&v), "a b • c");
        assert_eq!((plano(&[]), en_linea(&[])), (String::new(), vec![]));
    }

    #[test]
    fn cuando_solo_hay_emojis() {
        for si in [
            "👋",
            ":wave: 🔥",
            "👨‍👩‍👧‍👦🇨🇱👋🏽1️⃣❤️\n🏴󠁧󠁢󠁥󠁮󠁧󠁿",
            "❤",
            "☠",
            "🏳️‍🌈",
            "❤‍🔥",
            ":regional_indicator_a:",
            "🇨🇱🇪🇸",
            "👍👍👍👍👍👍",
        ] {
            assert!(solo_emojis(&discord(si)), "{si}");
        }
        for no in ["", "a", "1", "👋a", "👍👍👍👍👍👍👍", ":kekw:", "#", "\u{200d}", "\u{fe0f}", "👋."]
        {
            assert!(!solo_emojis(&discord(no)), "{no}");
        }
    }

    #[test]
    fn de_verdad() {
        assert_eq!(
            d(
                "No tracks have been playing for the past 3 minutes, leaving :wave:<br><br>This can be disabled by using \
               the **[premium](https://www.patreon.com/Jockie)** command `24/7`, for more information check out the \
               `perks` command!"
            ),
            "No tracks have been playing for the past 3 minutes, leaving 👋\n\nThis can be disabled by using the \
             ne{premium} command k{24/7}, for more information check out the k{perks} command!"
        );
        assert_eq!(
            d("**[Yo Quiero Tener Un Fundo by Lorgio Rodriguez](https://www.deezer.com/track/2751930981)** has been \
               skipped by **&lt;@1582176306358132961&gt;** (requester privilege)"),
            "ne{Yo Quiero Tener Un Fundo by Lorgio Rodriguez} has been skipped by nm{@alguien} (requester privilege)"
        );
    }

    /// Todo lo que hay fuera, y lo que siempre tiene que cumplir lo que sale.
    fn todo(s: &str) {
        for f in [normal, discord, chat] {
            let v = f(s);
            for t in [&v, &en_linea(&v)] {
                assert!(t.iter().all(|t| !t.texto.is_empty()), "{s:?}");
                assert!(t.windows(2).all(|p| p[0].e != p[1].e), "{s:?}");
            }
            let p = plano(&v);
            assert!(p.trim() == p && p.chars().all(|c| visible(c) == Some(c) && c != '\n'), "{s:?}");
            solo_emojis(&v);
        }
    }

    #[test]
    fn a_lo_bruto() {
        #[rustfmt::skip]
        const PIEZAS: [&str; 62] = [
            "*", "**", "_", "__", "~~", "~", "||", "|", "`", "```", "[", "]", "(", ")", "](", "](https://x.cl)", "<",
            ">", "<@", "<@1>", "<t:", "<t:1:R>", "<:a:1>", "</a:1>", "&", "&lt;", "&gt;", "&amp;", "&#x", ";", "<br>",
            "<b>", "</b>", "<a href=\"", "\"", "'", "\n", " ", "# ", "- ", "> ", ">>> ", "-# ", "\\", ":", ":wave:",
            ":skin-tone-2:", "@", "#", "https://", ".", "ñ", "a", "7", "漢", "👋", "🏽", "\u{200d}", "\u{fe0f}",
            "\u{2068}", "\u{2069}", "🇨",
        ];
        let mut x = 12345u64;
        let mut azar = |n: usize| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) as usize % n
        };
        for _ in 0..6000 {
            let s: String = (0..azar(40)).map(|_| PIEZAS[azar(PIEZAS.len())]).collect();
            todo(&s);
        }
    }

    #[test]
    fn lo_muy_largo_no_tarda() {
        for m in [
            "*",
            "[",
            "<",
            "`",
            "|",
            "_",
            "*[<`|_",
            "*a ",
            "_a ",
            "[a](http://",
            "](http://",
            "<b \"",
            "&",
            ":a:",
            ":zz: ",
            "\u{2068}@",
            "http://a)",
            "**a*",
            "` `` ",
            "\n",
            "- ",
            "~~",
            "ñ",
        ] {
            let s = m.repeat(100_000 / m.len());
            let t = Instant::now();
            todo(&s);
            let t = t.elapsed();
            println!("{m:?}: {t:?}");
            assert!(t < Duration::from_secs(1), "{m:?}: {t:?}");
        }
        assert_eq!(plano(&normal(&"ñ".repeat(5000))).chars().count(), TOPE);
    }
}
