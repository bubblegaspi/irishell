//! Lo que habla por D-Bus: aquí llegan las notificaciones de las apps y los iconos de la bandeja del sistema. Va en su
//! propio hilo y cuenta por un canal lo que pasa; lo que se le pide se hace en otros, para que una app que no contesta no
//! pare a nadie.

use crate::iconos;
use crate::reproductor::{self, Estado};
use calloop::channel::Sender;
use futures_util::StreamExt;
use image::{DynamicImage, RgbImage, RgbaImage};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use zbus::fdo::RequestNameFlags;
use zbus::message::{Header, Type};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Structure, Variant, block_on, interface};

const AVISOS: &str = "org.freedesktop.Notifications";
const EN_AVISOS: &str = "/org/freedesktop/Notifications";
const VIGIA: &str = "org.kde.StatusNotifierWatcher";
const EN_VIGIA: &str = "/StatusNotifierWatcher";
const ICONO: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
pub const PROPIEDADES: &str = "org.freedesktop.DBus.Properties";
/// Lo que se espera a que conteste una app.
const PACIENCIA: Duration = Duration::from_secs(4);
/// Las caras que nadie ha vuelto a usar en este tiempo se borran: es lo que dura el historial.
const VIEJAS: Duration = Duration::from_secs(30 * 86400);

/// Lo que pasa.
pub enum Suceso {
    /// Una notificación, con la misma forma con la que las manda Quickshell.
    Nota(Value),
    /// La app ya no la quiere.
    Cierra(u64),
    /// Las notificaciones llegan aquí, o a otro programa.
    Manda(bool),
    /// Un programa de la bandeja, nuevo o que ha cambiado.
    Icono(Icono),
    SinIcono(String),
    /// Ha cambiado quién lleva la lista: se empieza de cero.
    Vacia,
    /// Los que hay, en su orden: cada uno tarda lo suyo en decir cómo es.
    Lista(Vec<String>),
    /// El menú de un programa.
    Menu(String, Vec<Opcion>),
    /// Ese menú ya no es como era.
    MenuViejo(String),
    /// Un reproductor, nuevo o que ha cambiado, y uno que se ha ido.
    Suena(Estado),
    Calla(String),
}

/// Un programa de la bandeja.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Icono {
    /// Por qué se le reconoce: su nombre en el bus y dónde está dentro de él.
    pub quien: String,
    pub nombre: String,
    /// El archivo.
    pub dibujo: Option<String>,
    /// Dónde está su menú, si tiene.
    pub menu: Option<String>,
    /// No hace nada al pulsarlo: solo tiene menú.
    pub solo_menu: bool,
    /// Lo que se llama en el bus de verdad quien lo lleva.
    dueno: String,
}

/// Una línea de un menú.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Opcion {
    pub id: i32,
    pub texto: String,
    pub raya: bool,
    pub activa: bool,
    /// Lleva una marca que se pone y se quita; `true`, es de las de elegir una.
    pub redonda: bool,
    pub puesta: bool,
    pub hijas: Vec<Opcion>,
    /// Tiene dentro otras, aunque aún no se sepan.
    pub abre: bool,
}

/// Lo que se le cuenta a la app que mandó una notificación, en el orden en que pasa.
enum Vuelta {
    Accion(u32, String),
    Respuesta(u32, String),
    Cerrada(u32, u32),
}

/// Por qué se ha cerrado una notificación, con el número con el que se dice.
#[derive(Clone, Copy)]
pub enum Porque {
    Tiempo = 1,
    Quitada = 2,
    LaApp = 3,
}

type Lista = Arc<Mutex<Vec<String>>>;

#[derive(Clone)]
pub struct Bus {
    pub con: Connection,
    pub manda: Sender<Suceso>,
    vueltas: mpsc::Sender<Vuelta>,
    /// A qué reproductores hay que preguntarles cómo están.
    pub suenan: mpsc::Sender<String>,
}

/// `None` si no hay bus: la shell sigue sin él.
pub fn abrir(manda: Sender<Suceso>) -> Option<Bus> {
    let lista = Lista::default();
    let avisos = Avisos { manda: manda.clone(), ultima: AtomicU32::new(0) };
    let hecha = block_on(async {
        zbus::connection::Builder::session()
            .method_timeout(PACIENCIA)
            .serve_at(EN_AVISOS, avisos)
            .serve_at(EN_VIGIA, Vigia { lista: lista.clone() })
            .build()
            .await
    });
    let con = hecha.map_err(|e| eprintln!("irishell: sin D-Bus: {e}")).ok()?;
    let (vueltas, recibe) = mpsc::channel();
    let (suenan, por_quien) = mpsc::channel();
    let bus = Bus { con: con.clone(), manda, vueltas, suenan };
    let mio = bus.clone();
    std::thread::spawn(move || mio.preguntar_por_la_musica(por_quien));
    let mio = bus.clone();
    std::thread::spawn(move || {
        if let Err(e) = block_on(mio.escuchar(lista)) {
            eprintln!("irishell: D-Bus: {e}");
        }
    });
    std::thread::spawn(move || {
        for v in recibe {
            _ = block_on(contar(&con, v));
        }
    });
    std::thread::spawn(limpiar);
    Some(bus)
}

async fn contar(con: &Connection, v: Vuelta) -> zbus::Result<()> {
    let nadie = None::<&str>;
    match v {
        Vuelta::Accion(id, cual) => con.emit_signal(nadie, EN_AVISOS, AVISOS, "ActionInvoked", &(id, cual)).await,
        Vuelta::Respuesta(id, s) => con.emit_signal(nadie, EN_AVISOS, AVISOS, "NotificationReplied", &(id, s)).await,
        Vuelta::Cerrada(id, por) => con.emit_signal(nadie, EN_AVISOS, AVISOS, "NotificationClosed", &(id, por)).await,
    }
}

impl Bus {
    // ---- las notificaciones

    pub fn accion(&self, id: u64, cual: &str) {
        _ = self.vueltas.send(Vuelta::Accion(id as u32, cual.to_owned()));
    }
    pub fn responder(&self, id: u64, texto: &str) {
        _ = self.vueltas.send(Vuelta::Respuesta(id as u32, texto.to_owned()));
    }
    pub fn cerrada(&self, id: u64, por: Porque) {
        _ = self.vueltas.send(Vuelta::Cerrada(id as u32, por as u32));
    }

    // ---- la bandeja

    /// Lo hace otro hilo: la app puede tardar en contestar, o no contestar.
    pub fn aparte(&self, que: impl AsyncFnOnce(&Bus) -> zbus::Result<()> + Send + 'static) {
        let bus = self.clone();
        std::thread::spawn(move || {
            if let Err(e) = block_on(que(&bus)) {
                eprintln!("irishell: D-Bus: {e}");
            }
        });
    }

    pub fn activar(&self, quien: &str, con_el_de_en_medio: bool) {
        let quien = quien.to_owned();
        let que = if con_el_de_en_medio { "SecondaryActivate" } else { "Activate" };
        self.aparte(async move |b| {
            let (nombre, sitio) = partir(&quien);
            b.con.call_method(Some(nombre), sitio, Some(ICONO), que, &(0i32, 0i32)).await.map(drop)
        });
    }

    /// Pide el menú entero. `dentro`: el submenú que se va a ver, que algunas apps lo llenan entonces.
    pub fn pedir_menu(&self, quien: &str, sitio: &str, dentro: i32) {
        let (quien, sitio) = (quien.to_owned(), sitio.to_owned());
        self.aparte(async move |b| {
            let (nombre, _) = partir(&quien);
            let sitio = sitio.as_str();
            // Hay quien no lo tiene, y da igual.
            _ = b.con.call_method(Some(nombre), sitio, Some(MENU), "AboutToShow", &(dentro,)).await;
            let todas: Vec<&str> = Vec::new();
            let r = b.con.call_method(Some(nombre), sitio, Some(MENU), "GetLayout", &(0i32, -1i32, todas)).await?;
            let cuerpo = r.body();
            let (_, raiz): (u32, Linea<'_>) = cuerpo.deserialize()?;
            _ = b.manda.send(Suceso::Menu(quien.clone(), opciones(&raiz.2)));
            Ok(())
        });
    }

    pub fn elegir(&self, quien: &str, sitio: &str, cual: i32) {
        let (quien, sitio) = (quien.to_owned(), sitio.to_owned());
        self.aparte(async move |b| {
            let (nombre, _) = partir(&quien);
            let que = (cual, "clicked", Variant::from(0i32), 0u32);
            b.con.call_method(Some(nombre), sitio.as_str(), Some(MENU), "Event", &que).await.map(drop)
        });
    }

    fn mirar(&self, quien: String) {
        self.aparte(async move |b| {
            // El que se acaba de ir también llega aquí: no es un fallo.
            if let Ok(i) = b.leer(&quien).await {
                _ = b.manda.send(Suceso::Icono(i));
            }
            Ok(())
        });
    }

    async fn leer(&self, quien: &str) -> zbus::Result<Icono> {
        let (nombre, sitio) = partir(quien);
        let r = self.con.call_method(Some(nombre), sitio, Some(PROPIEDADES), "GetAll", &(ICONO,)).await?;
        let dueno = r.header().sender().map(|s| s.to_string()).unwrap_or_default();
        let cuerpo = r.body();
        let p: HashMap<String, Variant<'_>> = cuerpo.deserialize()?;
        let s = |k: &str| texto(p.get(k)).unwrap_or_default();
        let menu = match p.get("Menu") {
            Some(Variant::ObjectPath(o)) => Some(o.to_string()),
            otro => texto(otro),
        };
        let rotulo = match p.get("ToolTip") {
            Some(Variant::Structure(t)) => texto(t.fields().get(2)).unwrap_or_default(),
            _ => String::new(),
        };
        let llama = s("Status") == "NeedsAttention";
        let suyo =
            |nombre: &str, puntos: &str| en_tema(&s("IconThemePath"), &s(nombre)).or_else(|| pixeles(p.get(puntos)));
        let dibujo = llama.then(|| suyo("AttentionIconName", "AttentionIconPixmap")).flatten();
        Ok(Icono {
            quien: quien.to_owned(),
            nombre: [rotulo, s("Title"), s("Id")].into_iter().find(|s| !s.is_empty()).unwrap_or_default(),
            dibujo: dibujo.or_else(|| suyo("IconName", "IconPixmap")),
            menu: menu.filter(|m| m.len() > 1 && m != "/NO_DBUSMENU"),
            solo_menu: matches!(p.get("ItemIsMenu"), Some(Variant::Bool(true))),
            dueno,
        })
    }

    // ---- lo que se oye

    async fn escuchar(self, lista: Lista) -> zbus::Result<()> {
        let senal = |de: &'static str| MatchRule::builder().msg_type(Type::Signal).interface(de);
        let reglas = [
            senal("org.freedesktop.DBus").sender("org.freedesktop.DBus").member("NameOwnerChanged").build()?,
            senal(VIGIA).build()?,
            senal(ICONO).build()?,
            senal(MENU).build()?,
            senal(PROPIEDADES).path(reproductor::RUTA).member("PropertiesChanged").build()?,
            senal(reproductor::SUENA).member("Seeked").build()?,
        ];
        let mut oidos = Vec::new();
        for r in reglas {
            oidos.push(MessageStream::for_match_rule(r, &self.con, None).await?);
        }
        let mut oido = futures_util::stream::select_all(oidos);
        // Si los tiene otro, se espera el turno: en cuanto los suelte son de aquí.
        let espera = RequestNameFlags::empty();
        self.con.request_name_with_flags(AVISOS, espera).await?;
        self.con.request_name_with_flags(VIGIA, espera).await?;
        let yo = self.con.unique_name().map(|n| n.to_string()).unwrap_or_default();
        let manda = self.dueno(AVISOS).await.is_some_and(|d| d == yo);
        _ = self.manda.send(Suceso::Manda(manda));
        self.empezar();
        let bus = Some("org.freedesktop.DBus");
        let r = self.con.call_method(bus, "/org/freedesktop/DBus", bus, "ListNames", &()).await?;
        for n in r.body().deserialize::<Vec<String>>()?.iter().filter(|n| n.starts_with(reproductor::PREFIJO)) {
            if let Some(d) = self.dueno(n).await {
                self.preguntar_a(&d);
            }
        }
        while let Some(m) = oido.next().await {
            let Ok(m) = m else { continue };
            let h = m.header();
            let (Some(de), Some(que)) = (h.interface(), h.member()) else { continue };
            let sitio = h.path().map(|p| p.to_string()).unwrap_or_default();
            let quien = h.sender().map(|s| s.to_string()).unwrap_or_default();
            match (de.as_str(), que.as_str()) {
                ("org.freedesktop.DBus", _) => {
                    let cuerpo = m.body();
                    let Ok((nombre, viejo, nuevo)) = cuerpo.deserialize::<(&str, &str, &str)>() else { continue };
                    match nombre {
                        n if n.starts_with(reproductor::PREFIJO) => {
                            if !viejo.is_empty() {
                                _ = self.manda.send(Suceso::Calla(viejo.to_owned()));
                            }
                            if !nuevo.is_empty() {
                                self.preguntar_a(nuevo);
                            }
                        }
                        AVISOS => _ = self.manda.send(Suceso::Manda(nuevo == yo)),
                        VIGIA if !nuevo.is_empty() => {
                            _ = self.manda.send(Suceso::Vacia);
                            self.empezar();
                        }
                        _ if nuevo.is_empty() => self.se_fue(&lista, nombre).await,
                        _ => {}
                    }
                }
                (VIGIA, "StatusNotifierItemRegistered") => {
                    if let Ok(s) = m.body().deserialize::<String>() {
                        self.mirar(s);
                    }
                }
                (VIGIA, "StatusNotifierItemUnregistered") => {
                    if let Ok(s) = m.body().deserialize::<String>() {
                        _ = self.manda.send(Suceso::SinIcono(s));
                    }
                }
                (PROPIEDADES, _) | (reproductor::SUENA, _) => self.preguntar_a(&quien),
                (ICONO, _) => _ = self.manda.send(Suceso::Icono(Icono::cambiado(&quien, &sitio))),
                (MENU, "LayoutUpdated" | "ItemsPropertiesUpdated") => {
                    _ = self.manda.send(Suceso::MenuViejo(format!("{quien}{sitio}")));
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn dueno(&self, nombre: &str) -> Option<String> {
        let bus = Some("org.freedesktop.DBus");
        let r = self.con.call_method(bus, "/org/freedesktop/DBus", bus, "GetNameOwner", &(nombre,)).await.ok()?;
        r.body().deserialize::<String>().ok()
    }

    /// Se apunta con quien lleve la lista, sea quien sea, y mira los que ya hay.
    fn empezar(&self) {
        self.aparte(async move |b| {
            let yo = b.con.unique_name().map(|n| n.to_string()).unwrap_or_default();
            b.con.call_method(Some(VIGIA), EN_VIGIA, Some(VIGIA), "RegisterStatusNotifierHost", &(yo,)).await?;
            let que = (VIGIA, "RegisteredStatusNotifierItems");
            let r = b.con.call_method(Some(VIGIA), EN_VIGIA, Some(PROPIEDADES), "Get", &que).await?;
            let cuerpo = r.body();
            if let Variant::Array(v) = cuerpo.deserialize::<Variant<'_>>()? {
                let todos: Vec<String> = v.inner().iter().filter_map(|s| texto(Some(s))).collect();
                _ = b.manda.send(Suceso::Lista(todos.clone()));
                todos.into_iter().for_each(|s| b.mirar(s));
            }
            Ok(())
        });
    }

    /// Un programa ha cerrado: se borra lo que tuviera en la lista, si la lleva esta.
    async fn se_fue(&self, lista: &Lista, nombre: &str) {
        let suyos: Vec<String> = abrir_lista(lista).extract_if(.., |i| partir(i).0 == nombre).collect();
        for s in suyos {
            _ = self.con.emit_signal(None::<&str>, EN_VIGIA, VIGIA, "StatusNotifierItemUnregistered", &(s,)).await;
        }
    }

    /// Vuelve a mirar los de ese programa que ya se conocen.
    pub fn otra_vez(&self, quien: &str) {
        self.mirar(quien.to_owned());
    }
}

impl Icono {
    /// Solo dice que el de ahí ha cambiado: hay que volver a mirarlo.
    pub fn cambiado(dueno: &str, sitio: &str) -> Self {
        Self { quien: format!("{dueno}{sitio}"), ..Default::default() }
    }

    #[cfg(test)]
    pub fn de_prueba(quien: &str, nombre: &str, menu: Option<&str>) -> Self {
        let menu = menu.map(str::to_owned);
        Self { quien: quien.into(), nombre: nombre.into(), menu, dueno: ":1.0".into(), ..Default::default() }
    }

    pub fn hay_que_mirarlo(&self) -> bool {
        self.dueno.is_empty()
    }

    /// El que ha cambiado es este: en los avisos va con el nombre de verdad.
    pub fn es(&self, otro: &str) -> bool {
        self.quien == otro || format!("{}{}", self.dueno, partir(&self.quien).1) == otro
    }

    pub fn es_su_menu(&self, cual: &str) -> bool {
        self.menu.as_ref().is_some_and(|m| format!("{}{m}", self.dueno) == cual)
    }
}

fn abrir_lista(l: &Lista) -> std::sync::MutexGuard<'_, Vec<String>> {
    l.lock().unwrap_or_else(PoisonError::into_inner)
}

/// El nombre en el bus, y el sitio dentro de él.
fn partir(quien: &str) -> (&str, &str) {
    quien.find('/').map_or((quien, "/StatusNotifierItem"), |i| quien.split_at(i))
}

fn texto(v: Option<&Variant<'_>>) -> Option<String> {
    match v? {
        Variant::Str(s) => Some(s.to_string()),
        Variant::ObjectPath(s) => Some(s.to_string()),
        Variant::Variant(v) => texto(Some(v)),
        _ => None,
    }
}

// ---- el menú

/// Una línea como viene: su número, lo que se sabe de ella y las que tiene dentro.
type Linea<'a> = (i32, HashMap<String, Variant<'a>>, Vec<Variant<'a>>);

fn opciones(v: &[Variant<'_>]) -> Vec<Opcion> {
    v.iter().filter_map(opcion).collect()
}

/// `None` si no se tiene que ver.
fn opcion(v: &Variant<'_>) -> Option<Opcion> {
    let s: &Structure<'_> = match v {
        Variant::Variant(v) => return opcion(v),
        Variant::Structure(s) => s,
        _ => return None,
    };
    let [Variant::I32(id), Variant::Dict(p), Variant::Array(hijas)] = s.fields() else { return None };
    let dentro = |k: &str| {
        let v = p.iter().find(|(c, _)| matches!(c, Variant::Str(c) if c.as_str() == k)).map(|(_, v)| v);
        match v {
            Some(Variant::Variant(v)) => Some(&**v),
            v => v,
        }
    };
    let no = |k: &str| matches!(dentro(k), Some(Variant::Bool(false)));
    if no("visible") {
        return None;
    }
    let hijas = opciones(hijas.inner());
    Some(Opcion {
        id: *id,
        texto: sin_tecla(&texto(dentro("label")).unwrap_or_default()),
        raya: texto(dentro("type")).as_deref() == Some("separator"),
        activa: !no("enabled"),
        redonda: texto(dentro("toggle-type")).as_deref() == Some("radio"),
        puesta: texto(dentro("toggle-type")).is_some_and(|t| !t.is_empty())
            && matches!(dentro("toggle-state"), Some(Variant::I32(1))),
        abre: !hijas.is_empty() || texto(dentro("children-display")).as_deref() == Some("submenu"),
        hijas,
    })
}

/// Un guion bajo señala la tecla de esa línea; dos son uno de verdad.
fn sin_tecla(s: &str) -> String {
    let mut c = s.chars().peekable();
    let mut v = String::new();
    while let Some(x) = c.next() {
        if x != '_' || c.next_if_eq(&'_').is_some() {
            v.push(x);
        }
    }
    v
}

// ---- las imágenes

/// El icono con ese nombre, que puede estar en una carpeta de la propia app.
fn en_tema(carpeta: &str, nombre: &str) -> Option<String> {
    if nombre.is_empty() {
        return None;
    }
    if !carpeta.is_empty() && !nombre.contains('/') {
        let en = |d: &Path| ["svg", "png"].map(|e| d.join(format!("{nombre}.{e}"))).into_iter().find(|p| p.is_file());
        let raiz = Path::new(carpeta);
        if let Some(p) = en(raiz).or_else(|| dentro(raiz, 4, &en)) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    iconos::archivo(nombre).filter(|p| Path::new(p).is_file())
}

fn dentro(d: &Path, hondo: u8, en: &impl Fn(&Path) -> Option<PathBuf>) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(d).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).take(64).collect();
    v.sort_unstable();
    v.iter().find_map(|d| en(d).or_else(|| if hondo > 0 { dentro(d, hondo - 1, en) } else { None }))
}

/// El más grande de los que da la app, punto a punto.
fn pixeles(v: Option<&Variant<'_>>) -> Option<String> {
    let Variant::Array(v) = v? else { return None };
    let uno = |v: &Variant<'_>| -> Option<(u32, u32, Vec<u8>)> {
        let Variant::Structure(s) = v else { return None };
        let [Variant::I32(w), Variant::I32(h), Variant::Array(b)] = s.fields() else { return None };
        Some((u32::try_from(*w).ok()?, u32::try_from(*h).ok()?, bytes(b.inner())))
    };
    let (w, h, b) = v.inner().iter().filter_map(uno).max_by_key(|i| i.0)?;
    // Cada punto es alfa, rojo, verde y azul.
    let b: Vec<u8> = b.as_chunks::<4>().0.iter().flat_map(|[a, r, g, b]| [*r, *g, *b, *a]).collect();
    let d = DynamicImage::from(RgbaImage::from_raw(w, h, b)?);
    guardar(&crate::hypr::carpeta().join("irishell-tray"), d)
}

fn bytes(v: &[Variant<'_>]) -> Vec<u8> {
    v.iter().filter_map(|b| if let Variant::U8(b) = b { Some(*b) } else { None }).collect()
}

/// La imagen que trae una notificación: ancho, alto, lo que ocupa cada fila, si es transparente, y los puntos.
fn retrato(v: &OwnedVariant) -> Option<String> {
    let Variant::Structure(s) = &**v else { return None };
    let [
        Variant::I32(w),
        Variant::I32(h),
        Variant::I32(paso),
        Variant::Bool(_),
        Variant::I32(8),
        Variant::I32(n),
        Variant::Array(b),
    ] = s.fields()
    else {
        return None;
    };
    let [w, h, paso, n] = [*w, *h, *paso, *n].map(|x| usize::try_from(x).unwrap_or(0));
    let b = bytes(b.inner());
    if w == 0 || h == 0 || !(3..=4).contains(&n) || paso < w * n || b.len() < paso * (h - 1) + w * n {
        return None;
    }
    let puntos: Vec<u8> = (0..h).flat_map(|y| &b[y * paso..][..w * n]).copied().collect();
    let (w, h) = (w as u32, h as u32);
    let d = match n {
        3 => DynamicImage::from(RgbImage::from_raw(w, h, puntos)?),
        _ => DynamicImage::from(RgbaImage::from_raw(w, h, puntos)?),
    };
    guardar(&caras(), d)
}

fn caras() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache/osd-faces")
}

/// En un archivo que se llama como lo que tiene dentro: la misma cara, el mismo archivo.
fn guardar(en: &Path, d: DynamicImage) -> Option<String> {
    let d = if d.width().max(d.height()) > 128 { d.thumbnail(128, 128) } else { d };
    let mut h = DefaultHasher::new();
    (d.width(), d.as_bytes()).hash(&mut h);
    let sitio = en.join(format!("{:016x}.png", h.finish()));
    match std::fs::File::options().write(true).open(&sitio) {
        Ok(f) => _ = f.set_modified(SystemTime::now()), // se sigue usando
        Err(_) => {
            std::fs::create_dir_all(en).ok()?;
            let parte = sitio.with_extension("parte");
            d.save_with_format(&parte, image::ImageFormat::Png).ok()?;
            std::fs::rename(&parte, &sitio).ok()?;
        }
    }
    Some(sitio.to_string_lossy().into_owned())
}

fn limpiar() {
    for f in std::fs::read_dir(caras()).into_iter().flatten().flatten() {
        let vieja = f.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
        if vieja.is_some_and(|v| v > VIEJAS) && f.path().extension().is_some_and(|e| e == "png") {
            _ = std::fs::remove_file(f.path());
        }
    }
}

// ---- lo que se ofrece en el bus

struct Avisos {
    manda: Sender<Suceso>,
    ultima: AtomicU32,
}

type Pistas = HashMap<String, OwnedVariant>;

#[interface(name = "org.freedesktop.Notifications")]
impl Avisos {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: Pistas,
        expire_timeout: i32,
    ) -> u32 {
        let id = match replaces_id {
            0 => self.ultima.fetch_add(1, Ordering::Relaxed) + 1,
            id => {
                self.ultima.fetch_max(id, Ordering::Relaxed);
                id
            }
        };
        let n = leer_nota(id, app_name, app_icon, [summary, body], &actions, &hints, expire_timeout);
        _ = self.manda.send(Suceso::Nota(n));
        id
    }

    fn close_notification(&self, id: u32) {
        _ = self.manda.send(Suceso::Cierra(id.into()));
    }

    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "body-markup", "actions", "icon-static", "inline-reply"]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("irishell", "bubblegaspi", env!("CARGO_PKG_VERSION"), "1.2")
    }
}

fn leer_nota(
    id: u32,
    app: String,
    icono: String,
    [titulo, cuerpo]: [String; 2],
    acciones: &[String],
    p: &Pistas,
    dura: i32,
) -> Value {
    let s = |k: &str| p.get(k).and_then(|v| texto(Some(v)));
    let si = |k: &str| matches!(p.get(k).map(|v| &**v), Some(Variant::Bool(true)));
    let cara = ["image-data", "image_data", "icon_data"].iter().find_map(|k| retrato(p.get(*k)?));
    let cara = cara.or_else(|| s("image-path").or_else(|| s("image_path")));
    let (responde, acciones): (Vec<_>, Vec<_>) =
        acciones.as_chunks::<2>().0.iter().partition(|[clave, _]| clave == "inline-reply");
    let pista = s("x-kde-reply-placeholder-text").or(responde.first().map(|[_, t]| t.clone()));
    json!({
        "id": id, "app": app, "title": titulo, "body": cuerpo, "icon": icono, "face": cara, "entry": s("desktop-entry"),
        "actions": acciones.iter().map(|[id, t]| json!({"id": id, "text": t})).collect::<Vec<_>>(),
        "critical": matches!(p.get("urgency").map(|v| &**v), Some(Variant::U8(2))),
        "transient": si("transient"), "timeout": dura.max(0), "reply": !responde.is_empty(), "placeholder": pista,
    })
}

/// La lista de la bandeja, que alguien tiene que llevar. Si ya la lleva otro programa, se le pregunta a él.
struct Vigia {
    lista: Lista,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Vigia {
    async fn register_status_notifier_item(
        &self,
        service: String,
        #[zbus(header)] h: Header<'_>,
        #[zbus(signal_emitter)] e: SignalEmitter<'_>,
    ) {
        // Unas apps dan su nombre en el bus, y otras solo el sitio.
        let de = h.sender().map(|s| s.to_string()).unwrap_or_default();
        let quien = match service.as_str() {
            s if s.starts_with('/') => format!("{de}{s}"),
            s if s.contains('/') => s.to_owned(),
            s => format!("{s}/StatusNotifierItem"),
        };
        let nuevo = {
            let mut l = abrir_lista(&self.lista);
            let nuevo = !l.contains(&quien);
            if nuevo {
                l.push(quien.clone());
            }
            nuevo
        };
        if nuevo {
            _ = Self::status_notifier_item_registered(&e, &quien).await;
        }
    }

    async fn register_status_notifier_host(&self, service: String, #[zbus(signal_emitter)] e: SignalEmitter<'_>) {
        _ = service;
        _ = Self::status_notifier_host_registered(&e).await;
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        abrir_lista(&self.lista).clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(e: &SignalEmitter<'_>, service: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(e: &SignalEmitter<'_>, service: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(e: &SignalEmitter<'_>) -> zbus::Result<()>;
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn separa_el_nombre_del_sitio() {
        assert_eq!(partir(":1.73/org/ayatana/x"), (":1.73", "/org/ayatana/x"));
        assert_eq!(partir("org.a.B-1"), ("org.a.B-1", "/StatusNotifierItem"));
    }

    #[test]
    fn quita_las_teclas_de_los_menus() {
        assert_eq!(sin_tecla("_Salir"), "Salir");
        assert_eq!(sin_tecla("a__b _c_"), "a_b c");
    }

    #[test]
    fn lee_lo_que_manda_una_app() {
        let p: Pistas =
            [("urgency", Variant::U8(2)), ("transient", Variant::Bool(true)), ("image-path", Variant::from("/a.png"))]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.try_into_owned().unwrap()))
                .collect();
        let a = ["default", "Abrir", "inline-reply", "Contestar", "suelta"].map(String::from);
        let n = leer_nota(7, "x".into(), "i".into(), ["t".into(), "c".into()], &a, &p, -1);
        assert_eq!(n["actions"], json!([{"id": "default", "text": "Abrir"}]));
        assert!(n["critical"] == true && n["transient"] == true && n["reply"] == true && n["timeout"] == 0);
        assert_eq!((n["face"].as_str(), n["placeholder"].as_str()), (Some("/a.png"), Some("Contestar")));
    }
}
