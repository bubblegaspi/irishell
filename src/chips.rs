//! Los chips de la barra. Cada uno dice lo que ocupa y luego se pinta donde le toque.

use crate::animar::Curva;
use crate::barra::{ALTO, C, Quien, Vista};
use crate::color::{con_alfa, legible, mezcla};
use crate::espacios;
use crate::globo::Dibujo;
use crate::reloj::ms;
use crate::tema::Tinta;
use crate::zona::{Letra, Peso, Zona, caja, cubrir, letra};
use egui::{Align, Color32, Rect, pos2, vec2};
use serde_json::Value;

const MEDIO: f32 = ALTO / 2.0;
/// Lo que mide un chip de alto cuando va suelto, y de donde cuelga lo suyo.
const CHIP: f32 = 22.0;
/// El naranja de Claude.
pub const NARANJA: Color32 = Color32::from_rgb(0xd9, 0x77, 0x57);
/// El morado de no molestar.
pub const CLARO: Color32 = Color32::from_rgb(0xa7, 0x8b, 0xfa);

/// Dónde ha quedado algo que se puede pulsar o señalar.
#[derive(Clone)]
pub struct Lugar {
    pub quien: Quien,
    pub r: Rect,
    /// De donde cuelga su globo.
    pub ancla: Rect,
}

type Pintor<'a> = Box<dyn FnOnce(&C, &Zona, f32, &mut Vec<Lugar>) + 'a>;

pub struct Pieza<'a> {
    pub nombre: String,
    pub ancho: f32,
    /// Lo que mide sin recoger: si ocupa menos, se recorta.
    entero: f32,
    /// Cuánto ha salido, de 0 a 1. Su hueco con el de al lado va igual.
    pub parte: f32,
    pub alfa: f32,
    /// Tiene el ratón encima.
    pub caliente: bool,
    pub con_fondo: bool,
    pub tinte: Option<Color32>,
    /// No tiene sitio propio en su zona: flota al lado.
    pub flota: bool,
    pinta: Pintor<'a>,
}

impl<'a> Pieza<'a> {
    pub fn nueva(nombre: &str, ancho: f32, pinta: impl FnOnce(&C, &Zona, f32, &mut Vec<Lugar>) + 'a) -> Self {
        Self {
            nombre: nombre.into(),
            ancho,
            entero: ancho,
            parte: 1.0,
            alfa: 1.0,
            caliente: false,
            con_fondo: true,
            tinte: None,
            flota: false,
            pinta: Box::new(pinta),
        }
    }

    /// Cuando cambia lo que mide, va hasta ahí. Solo para lo que cambia de golpe: perseguir algo que ya se está moviendo
    /// vuelve a empezar en cada cuadro y se queda atrás.
    fn medida(mut self, v: &mut Vista) -> Self {
        self.ancho = v.anim.hacia(("mide", &self.nombre), self.entero, 0.18, Curva::Llegar);
        self
    }

    /// Se recoge y se funde en vez de aparecer de golpe.
    fn recogida(mut self, v: &mut Vista, si: bool) -> Self {
        self.parte = v.anim.hacia(("recoge", &self.nombre), si as u8 as f32, 0.18, Curva::Llegar);
        self.ancho *= self.parte;
        self.alfa = v.anim.hacia(("funde", &self.nombre), si as u8 as f32, 0.18, Curva::Salir);
        self
    }

    pub fn se_ve(&self) -> bool {
        self.ancho > 0.5
    }

    pub fn pintar(self, c: &C, x: f32, sitios: &mut Vec<Lugar>) {
        let z = c.z.opaca(self.alfa);
        let z = if self.ancho < self.entero - 0.5 { z.recortada(caja(x, 0.0, self.ancho, ALTO)) } else { z };
        let antes = sitios.len();
        (self.pinta)(c, &z, x, sitios);
        // Lo que se está recogiendo no se pulsa por fuera de lo que se ve.
        for l in &mut sitios[antes..] {
            if self.nombre != "workspaces" {
                l.r.max.x = l.r.max.x.min(x + self.ancho);
            }
        }
    }
}

/// El chip con ese nombre. `None` si no existe o no toca verlo.
pub fn hacer<'a>(c: &C<'a>, v: &mut Vista, id: &str, en_medio: bool) -> Option<Pieza<'a>> {
    Some(match id {
        "clock" => reloj(c),
        "media" => musica(c, v),
        "dock" => accesos(c, v, en_medio),
        "workspaces" => espacios::hacer(c, v),
        "jobs" => trabajos(c, v, id, &["recorder", "timer", "download", "updates", "power"]),
        "recorder" => trabajos(c, v, id, &["recorder"]),
        "timer" => trabajos(c, v, id, &["timer"]),
        "claude" => claude(c, v),
        "caps" => mayusculas(c, v),
        "battery" => bateria(c, v),
        "mic" => micro(c, v),
        "notifications" => campana(c, v),
        "volume" => volumen(c, v),
        "network" => {
            let (baja, sube) = (ritmo(c.d.numero("sys", "rx")), ritmo(c.d.numero("sys", "tx")));
            let e = Estado {
                valor: format!("↓ {baja}  ↑ {sube}"), medida: "↓ 999 KB/s  ↑ 999 KB/s", ..Estado::de(c)
            };
            estado(c, v, id, Quien::Red, e).recogida(v, c.d.hay("sys"))
        }
        "cpu" => {
            let valor = format!("{}%", c.d.numero("sys", "cpu"));
            let e = Estado { glifo: Some('\u{f061a}'), valor, grados: c.d.numero("sys", "temp"), ..Estado::de(c) };
            estado(c, v, id, Quien::Procesador, e).recogida(v, c.d.hay("sys"))
        }
        "gpu" => {
            let valor = format!("{}%", c.d.numero("gpu", "gpu"));
            let e = Estado { glifo: Some('\u{f0379}'), valor, grados: c.d.numero("gpu", "temp"), ..Estado::de(c) };
            estado(c, v, id, Quien::Grafica, e).recogida(v, c.d.hay("gpu"))
        }
        "memory" => {
            let valor = format!("{} GiB", c.d.texto("sys", "mem"));
            let e = Estado { glifo: Some('\u{f035b}'), valor, medida: "99.9 GiB", ..Estado::de(c) };
            estado(c, v, id, Quien::Memoria, e).recogida(v, c.d.hay("sys"))
        }
        "updates" => {
            let valor = c.d.numero("updates", "count").to_string();
            let color_glifo = if c.d.si("updates", "big") { c.t.texto } else { c.t.tenue };
            let e = Estado { glifo: Some('\u{f03d5}'), valor, medida: "", color_glifo, ..Estado::de(c) };
            estado(c, v, id, Quien::Novedades, e).recogida(v, c.d.hay("updates"))
        }
        "tray" => bandeja(c, v),
        _ => return None,
    })
}

/// Con pocas anchuras distintas, para que lo de al lado apenas se mueva.
pub fn ritmo(bps: f32) -> String {
    let (kb, mb) = (bps / 1024.0, bps / 1024.0 / 1024.0);
    let corto = |n: f32| if n < 9.95 { format!("{n:.1}") } else { format!("{n:.0}") };
    match () {
        _ if bps < 999.5 => format!("{bps:.0} B/s"),
        _ if kb < 999.5 => format!("{} KB/s", corto(kb)),
        _ => format!("{} MB/s", corto(mb)),
    }
}

/// Un resplandor que va y viene mientras algo pide atención, y se apaga cuando deja de hacerlo.
pub fn respira(c: &C, v: &mut Vista, quien: &str, si: bool) -> f32 {
    let hay = v.anim.hacia(("urgente", quien), si as u8 as f32, 0.18, Curva::Salir);
    if hay < 0.01 {
        return 0.0;
    }
    v.no_mas_tarde(c.ahora);
    let onda = (1.0 - (c.ahora as f32 % 1.3 / 1.3 * std::f32::consts::TAU).cos()) / 2.0;
    hay * (0.08 + 0.3 * onda)
}

/// Un icono: el de la aplicación con sus colores, o una letra.
pub fn dibujar(c: &C, z: &Zona, d: &Dibujo, centro: egui::Pos2, lado: f32, tinta: Color32, aviva: bool) -> bool {
    match d {
        Dibujo::Letra(s) => z.icono_escalado(centro, *s, 15.0, tinta, lado / 16.0, false),
        Dibujo::Foto(f) => {
            let Some(foto) = c.fotos.ver(f) else { return false };
            let [a, b] = foto.nitida.resolution();
            let r = Rect::from_center_size(centro, vec2(lado, lado));
            let trozo = cubrir(a as f32 / b.max(1) as f32, 1.0);
            z.imagen(r, 0.0, foto.nitida.id(), trozo, 1.0);
            if aviva {
                z.imagen_sumada(r, foto.nitida.id(), trozo, 0.12);
            }
        }
    }
    true
}

fn uno(quien: Quien, x: f32, ancho: f32, alto: f32) -> Lugar {
    let ancla = caja(x, (ALTO - alto) / 2.0, ancho, alto);
    Lugar { quien, r: caja(x, 0.0, ancho, ALTO), ancla }
}

// ---- la izquierda y el centro

fn reloj<'a>(c: &C<'a>) -> Pieza<'a> {
    let l = letra(13.0, c.t.texto);
    let textos: Vec<(String, f32)> =
        c.d.reloj
            .textos()
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(|s| {
                let a = c.z.mide_cifras(&s, l);
                (s, a)
            })
            .collect();
    let ancho = textos.iter().map(|t| t.1 + 6.0).sum::<f32>() - 6.0;
    Pieza::nueva("clock", ancho, move |_, z, x, sitios| {
        let mut en = x;
        for (s, a) in &textos {
            z.cifras(caja(en, 0.0, *a, ALTO), Align::Min, s, l);
            en += a + 6.0;
        }
        sitios.push(uno(Quien::Reloj, x, ancho, ALTO));
    })
}

fn musica<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (d, t) = (c.d, c.t);
    let suena = d.si("media", "playing") && d.hay("media");
    let titulo = d.texto("media", "text").to_owned();
    let arte = d.texto("media", "art").to_owned();
    let color = v.color("musica", if suena { t.texto } else { t.tenue }, 0.18);
    let l = letra(13.0, color);
    let mide = c.z.mide(&titulo, l).min(320.0);
    let viva = c.fotos.ver(&arte).and_then(|f| f.viva).filter(|_| d.ajustes["media"]["coverColors"] != false);
    let acento = v.color("caratula", viva.map_or(t.acento, |s| legible(s, t.claro)), 0.5);
    if !arte.is_empty() {
        v.fotos.push(arte.clone());
    }
    let foto = v.anim.hacia("suena", suena as u8 as f32, 0.18, Curva::Salir);
    let onda = v.anim.hacia("onda", (suena && d.onda()) as u8 as f32, 0.18, Curva::Salir);
    let con_onda = if onda > 0.01 { 8.0 + 46.0 } else { 0.0 };
    if con_onda > 0.0 && c.espectro.sigue(c.ahora) {
        v.no_mas_tarde(c.ahora);
    }
    // La línea de avance va solo bajo la carátula y el título: con la onda cambiaría de largo al pausar y al seguir.
    let largo = 28.0 + mide;
    let ancho = largo + con_onda;
    let m = d.de("media");
    let n = |k: &str| m[k].as_f64().unwrap_or(0.0);
    // Dónde iba cuando lo dijo, y lo que ha pasado desde entonces.
    let pasado = if suena { (ms() - n("at")).max(0.0) / 1000.0 } else { 0.0 };
    let parte = if n("len") > 0.0 { ((n("pos") + pasado) / n("len")).clamp(0.0, 1.0) as f32 } else { 0.0 };
    Pieza::nueva("media", ancho, move |c, z, x, sitios| {
        let r = caja(x.round(), MEDIO.floor() - 10.0, 20.0, 20.0);
        let zf = z.opaca(0.55 + 0.45 * foto);
        match c.fotos.ver(&arte) {
            Some(f) => {
                let [a, b] = f.nitida.resolution();
                zf.imagen(r, 5.0, f.nitida.id(), cubrir(a as f32 / b.max(1) as f32, 1.0), 1.0);
            }
            None => zf.icono(r, if suena { '\u{f0386}' } else { '\u{f03e4}' }, 15.0, color),
        }
        z.texto(caja(x + 28.0, 0.0, mide, ALTO), Align::Min, &titulo, l);
        if onda > 0.01 {
            let zo = z.opaca(onda);
            for i in 0..12 {
                let alto = 2.0 + 16.0 * c.espectro.en(i, 12, c.ahora);
                let en = (x + 36.0 + mide).round() + 4.0 * i as f32;
                zo.rect(caja(en, MEDIO.floor() + 0.5 - alto / 2.0, 2.0, alto), 1.0, acento);
            }
        }
        z.rect(caja(x, ALTO - 5.0, largo, 2.0), 1.0, c.t.linea());
        if parte > 0.0 {
            z.rect(caja(x, ALTO - 5.0, (largo * parte).round(), 2.0), 1.0, acento);
        }
        sitios.push(uno(Quien::Musica, x, ancho, ALTO));
    })
    .medida(v)
    .recogida(v, d.hay("media"))
}

struct Acceso {
    nombre: String,
    dibujo: Option<Dibujo>,
    escala: f32,
    encima: bool,
    abierto: f32,
    brilla: f32,
    salto: f32,
}

fn accesos<'a>(c: &C<'a>, v: &mut Vista, flota: bool) -> Pieza<'a> {
    let d = c.d;
    let mut todos = Vec::new();
    for (i, (id, nombre, clases)) in d.accesos().into_iter().enumerate() {
        let suyas = d.suyas(&clases);
        let hay = !suyas.is_empty();
        let dibujo = d.entradas.de(&id).and_then(|e| d.entradas.icono(&e.icono)).map(Dibujo::Foto);
        v.fotos.extend(dibujo.as_ref().and_then(Dibujo::foto));
        let encima = v.encima(&Quien::App(i));
        // Salta hasta que sale su ventana.
        let desde = v.abriendo.get(&i).copied();
        if hay || desde.is_some_and(|t| c.ahora > t + 9.0) {
            v.abriendo.remove(&i);
        }
        let salto = match v.abriendo.get(&i) {
            Some(t) => {
                v.anim.sigue = true;
                let t = (c.ahora - t) as f32 % 0.75;
                let sube = |t: f32| 1.0 - (1.0 - t / 0.2).powi(2);
                if t < 0.2 {
                    5.0 * sube(t)
                } else if t < 0.4 {
                    5.0 * (1.0 - ((t - 0.2) / 0.2).powi(2))
                } else {
                    0.0
                }
            }
            None => 0.0,
        };
        let urgente = suyas.iter().any(|w| d.escritorio.urgente(w));
        todos.push(Acceso {
            nombre,
            dibujo,
            encima,
            escala: v.anim.hacia(("crece", i), if encima { 1.22 } else { 1.0 }, 0.14, Curva::Rebote),
            abierto: v.anim.hacia(("abierto", i), hay as u8 as f32, 0.2, Curva::Salir),
            brilla: respira(c, v, &format!("app {i}"), urgente),
            salto,
        });
    }
    let ancho = (todos.len() as f32 * 28.0 - 10.0).max(0.0);
    let mut p = Pieza::nueva("dock", ancho, move |c, z, x, sitios| {
        for (i, a) in todos.iter().enumerate() {
            let x = x.round() + 28.0 * i as f32;
            let centro = pos2(x + 9.0, MEDIO);
            if a.brilla > 0.01 {
                z.rect(Rect::from_center_size(centro, vec2(26.0, 22.0)), 8.0, c.t.acento.gamma_multiply(a.brilla));
            }
            let en = centro - vec2(0.0, a.salto);
            let hecho = a.dibujo.as_ref().is_some_and(|d| dibujar(c, z, d, en, 16.0 * a.escala, c.t.texto, a.encima));
            if !hecho {
                let inicial: String = a.nombre.chars().take(1).collect();
                z.texto(caja(x, 0.0, 18.0, ALTO), Align::Center, &inicial, letra(13.0, c.t.texto));
            }
            if a.abierto > 0.01 {
                let punto = c.t.acento.gamma_multiply(a.abierto);
                z.circulo(pos2(x + 9.0, ALTO - 4.5), 1.5 * (0.2 + 0.8 * a.abierto), punto);
            }
            let ancla = caja(x, 0.0, 18.0, ALTO);
            sitios.push(Lugar { quien: Quien::App(i), r: ancla.expand2(vec2(5.0, 0.0)), ancla });
        }
    });
    p.flota = flota;
    p
}

// ---- los de datos

struct Estado {
    glifo: Option<char>,
    /// Los iconos que cambian ocupan siempre lo mismo.
    fijo: bool,
    valor: String,
    /// Lo más ancho que puede ser: así el chip no cambia de tamaño.
    medida: &'static str,
    /// La temperatura, que solo se enseña si es mucha.
    grados: f32,
    color_glifo: Color32,
    color: Color32,
    alfa: f32,
    sube: f32,
}

impl Estado {
    fn de(c: &C) -> Self {
        Self {
            glifo: None,
            fijo: false,
            valor: String::new(),
            medida: "00%",
            grados: 0.0,
            color_glifo: c.t.tenue,
            color: c.t.texto,
            alfa: 1.0,
            sube: 0.0,
        }
    }
}

/// Lo que se dice un momento a la izquierda de un icono: cuánto ocupa y cuánto se ve.
struct Mensaje {
    texto: String,
    icono: Option<String>,
    claude: bool,
    ancho: f32,
    alfa: f32,
}

fn mensaje(c: &C, v: &mut Vista, quien: &Quien) -> Mensaje {
    let d = c.d.dichos.get(quien).cloned().unwrap_or_default();
    let si = d.hasta > c.ahora;
    let icono = d.icono.filter(|i| {
        c.fotos.ver(i).is_some() || !si || {
            v.fotos.push(i.clone());
            false
        }
    });
    if let Some(i) = &icono {
        v.fotos.push(i.clone());
    }
    let letras = c.z.mide(&d.texto, letra(12.0, c.t.texto)).min(280.0) + if icono.is_some() { 19.0 } else { 0.0 };
    let ancho = v.anim.hacia((quien, "dice"), if si { letras + 6.0 } else { 0.0 }, 0.42, Curva::Llegar);
    let alfa = v.anim.hacia((quien, "se lee"), si as u8 as f32, if si { 0.32 } else { 0.2 }, Curva::Pareja);
    Mensaje { texto: d.texto, icono, claude: d.claude, ancho, alfa }
}

impl Mensaje {
    fn pintar(&self, c: &C, z: &Zona, x: f32, color: Color32) {
        if self.ancho < 0.5 {
            return;
        }
        let z = z.recortada(caja(x, 0.0, self.ancho, ALTO)).opaca(self.alfa);
        let mut en = x;
        if let Some(foto) = self.icono.as_ref().and_then(|i| c.fotos.ver(i)) {
            let [a, b] = foto.nitida.resolution();
            let r = caja(en.round(), MEDIO.floor() - 7.0, 14.0, 14.0);
            z.imagen(r, 0.0, foto.nitida.id(), cubrir(a as f32 / b.max(1) as f32, 1.0), 1.0);
            en += 19.0;
        }
        let color = if self.claude { NARANJA } else { color };
        z.texto(caja(en, 0.0, 280.0, ALTO), Align::Min, &self.texto, letra(12.0, color));
    }
}

/// Un icono y un número, con lo que se dice a su lado cuando cambia.
fn estado<'a>(c: &C<'a>, v: &mut Vista, nombre: &str, quien: Quien, e: Estado) -> Pieza<'a> {
    let (z, l) = (c.z, letra(12.0, e.color));
    let m = mensaje(c, v, &quien);
    let glifo = e.glifo.map_or(0.0, |g| if e.fijo { 12.0 } else { z.tinta(g, 13.0) });
    let cabe = |s: &str| if s.is_empty() { 0.0 } else { z.mide_cifras(s, l).ceil() + 1.0 };
    let cuerpo = cabe(e.medida).max(z.mide_cifras(&e.valor, l));
    let quema = v.anim.hacia((&quien, "quema"), (e.grados > 75.0) as u8 as f32, 0.18, Curva::Salir);
    let calor = format!("{}°", e.grados);
    let con_calor = if quema > 0.01 { z.mide_cifras(&calor, l) + 5.0 } else { 0.0 };
    let base = glifo + 5.0 + cuerpo + con_calor + 12.0;
    let base = v.anim.hacia((&quien, "ancho"), base, 0.18, Curva::Salir);
    let encima = v.encima(&quien);
    let ancho = base + m.ancho;
    let mut p = Pieza::nueva(nombre, ancho, move |c, z, x, sitios| {
        m.pintar(c, z, x + 6.0, e.color);
        let zz = z.opaca(e.alfa).movida(vec2(0.0, e.sube));
        let mut en = x + 6.0 + m.ancho;
        if let Some(g) = e.glifo {
            zz.icono(caja(en, 0.0, glifo, ALTO), g, 13.0, e.color_glifo);
        }
        en += glifo + 5.0;
        let mide = zz.mide_cifras(&e.valor, l);
        zz.cifras(caja(en, 0.0, cuerpo, ALTO), Align::Center, &e.valor, l);
        if con_calor > 0.0 {
            let en = en + (cuerpo + mide) / 2.0 + 5.0;
            zz.opaca(quema).cifras(caja(en, 0.0, con_calor, ALTO), Align::Min, &calor, letra(12.0, c.t.error));
        }
        sitios.push(uno(quien, x, ancho, CHIP));
    });
    p.caliente = encima;
    p
}

fn volumen<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (d, t) = (c.d, c.t);
    let (cuanto, mudo) = (d.numero("volume", "volume"), d.si("volume", "muted"));
    let glifo = match cuanto {
        _ if mudo || cuanto == 0.0 => '\u{f075f}',
        n if n < 0.34 => '\u{f057f}',
        n if n < 0.67 => '\u{f0580}',
        _ => '\u{f057e}',
    };
    let color = v.color("volumen", if mudo || cuanto > 1.004 { t.error } else { t.texto }, 0.18);
    let (brillo, sentido) = d.golpe.map_or((0.0, 0.0), |g| (g.en(c.ahora), if g.sube { 1.0 } else { -1.0 }));
    let color = mezcla(color, t.acento, brillo);
    let e = Estado {
        glifo: Some(glifo),
        fijo: true,
        valor: format!("{:.0}%", (cuanto * 100.0).round()),
        medida: "0%",
        color_glifo: color,
        color,
        alfa: 1.0 - 0.25 * brillo,
        sube: -2.0 * sentido * brillo,
        grados: 0.0,
    };
    estado(c, v, "volume", Quien::Volumen, e).recogida(v, d.hay("volume"))
}

fn micro<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (d, t) = (c.d, c.t);
    let mudo = d.si("mic", "muted");
    let color = if mudo {
        t.error
    } else if d.si("mic", "used") {
        t.bien()
    } else {
        t.texto
    };
    let color = v.color("micro", color, 0.18);
    let m = mensaje(c, v, &Quien::Micro);
    let encima = v.encima(&Quien::Micro);
    let ancho = 24.0 + m.ancho;
    let mut p = Pieza::nueva("mic", ancho, move |c, z, x, sitios| {
        m.pintar(c, z, x + 6.0, color);
        let glifo = if mudo { '\u{f036d}' } else { '\u{f036c}' };
        z.icono(caja(x + 6.0 + m.ancho, 0.0, 12.0, ALTO), glifo, 13.0, color);
        sitios.push(uno(Quien::Micro, x, ancho, CHIP));
    });
    p.caliente = encima;
    p.recogida(v, d.hay("mic"))
}

fn campana<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (d, t) = (c.d, c.t);
    let (callada, sin_leer) = (d.si("bell", "dnd"), d.numero("bell", "unread"));
    let encima = v.encima(&Quien::Campana);
    let viva = encima || d.panel(c.monitor) == "notif" || (!callada && sin_leer > 0.0);
    let color = if viva { t.texto } else { t.tenue };
    let color = v.color("campana", if callada { mezcla(color, CLARO, 0.4) } else { color }, 0.1);
    let m = mensaje(c, v, &Quien::Campana);
    let l = letra(12.0, t.texto);
    let cuantas = match sin_leer {
        n if n > 99.0 => "99+".into(),
        n if n > 0.0 => n.to_string(),
        _ => String::new(),
    };
    let numero = if cuantas.is_empty() { 0.0 } else { 5.0 + c.z.mide_cifras(&cuantas, l) };
    let base = v.anim.hacia("campana", 24.0 + numero, 0.18, Curva::Salir);
    let ancho = base + m.ancho;
    let mut p = Pieza::nueva("notifications", ancho, move |c, z, x, sitios| {
        m.pintar(c, z, x + 6.0, color);
        let en = x + 6.0 + m.ancho;
        z.icono(caja(en, 0.0, 12.0, ALTO), if callada { '\u{f009b}' } else { '\u{f009a}' }, 13.0, color);
        z.cifras(caja(en + 17.0, 0.0, 60.0, ALTO), Align::Min, &cuantas, l);
        sitios.push(uno(Quien::Campana, x, ancho, CHIP));
    });
    p.caliente = encima;
    p.recogida(v, d.hay("bell"))
}

fn bateria<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let t = c.t;
    let mut todos: Vec<(char, f32, String, f32, Letra)> = Vec::new();
    for e in c.d.de("battery").as_array().into_iter().flatten() {
        let nivel = e["level"].as_f64().unwrap_or(-1.0) as f32;
        let color = match nivel {
            n if n < 0.0 && e["lost"] == true => t.tenue,
            n if n < 0.0 => t.texto,
            _ if e["charging"] == true => t.bien(),
            n if n <= 0.1 => t.error,
            n if n <= 0.2 => t.ojo(),
            _ => t.texto,
        };
        let glifo = e["glyph"].as_str().and_then(|s| s.chars().next()).unwrap_or(' ');
        let texto = if nivel < 0.0 { String::new() } else { format!("{:.0}%", nivel * 100.0) };
        let l = letra(12.0, color);
        let mide = if texto.is_empty() { 0.0 } else { 4.0 + c.z.mide_cifras(&texto, l) };
        todos.push((glifo, c.z.tinta(glifo, 13.0), texto, mide, l));
    }
    let ancho = 12.0 + todos.iter().map(|e| e.1 + e.3 + 13.0).sum::<f32>() - 13.0;
    let ancho = v.anim.hacia("bateria", ancho.max(12.0), 0.18, Curva::Salir);
    let encima = v.encima(&Quien::Bateria);
    let mut p = Pieza::nueva("battery", ancho, move |c, z, x, sitios| {
        let mut en = x + 6.0;
        for (i, (glifo, a, texto, mide, l)) in todos.iter().enumerate() {
            if i > 0 {
                z.rect(caja(en, MEDIO - 5.0, 1.0, 10.0), 0.5, c.t.linea());
                en += 7.0;
            }
            z.icono(caja(en, 0.0, *a, ALTO), *glifo, 13.0, l.color);
            z.cifras(caja(en + a + 4.0, 0.0, 80.0, ALTO), Align::Min, texto, *l);
            en += a + mide + 6.0;
        }
        sitios.push(uno(Quien::Bateria, x, ancho, CHIP));
    });
    p.caliente = encima;
    p.recogida(v, c.d.hay("battery"))
}

fn mayusculas<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (si, juntos) = (c.d.hay("caps"), c.d.juntos());
    let (lado, alto, redondeo) = pastilla(c);
    let l = letra(10.0, c.t.texto).fuerte();
    const LETRAS: [&str; 5] = ["M", "A", "Y", "Ú", "S"];
    let anchos = LETRAS.map(|s| c.z.mide(s, l) + 0.8);
    let mide = 12.0 + 5.0 + anchos.iter().sum::<f32>() + 16.0;
    let e = v.anim.hacia("mayusculas", if si { 1.0 } else { 0.8 }, 0.3, Curva::Pasarse(1.6));
    let sube = v.anim.hacia("flecha", si as u8 as f32, 0.36, Curva::Salir);
    let mut p = Pieza::nueva("caps", mide + if juntos { 6.0 } else { 3.0 }, move |c, z, x, sitios| {
        let r = caja(x + lado, (ALTO - alto) / 2.0, mide, alto);
        let ze = z.escalada(r.center(), e);
        ze.rect(r, redondeo, con_alfa(c.t.texto, 0.1));
        ze.borde(r, redondeo, 1.0, c.t.linea());
        let en = caja(r.left() + 8.0, 5.0 * (1.0 - sube), 12.0, ALTO);
        ze.opaca(sube).icono(en, '\u{f030e}', 13.0, c.t.texto);
        let mut en = r.left() + 25.0;
        for (s, a) in LETRAS.iter().zip(anchos) {
            ze.texto(caja(en, 0.0, a, ALTO), Align::Min, s, l);
            en += a;
        }
        sitios.push(uno(Quien::Mayusculas, x, mide, CHIP));
    });
    p.con_fondo = false;
    p.recogida(v, si)
}

/// Una pastilla dentro del panel de los chips deja 3 px a cada lado: `[lado, alto, redondeo]`.
fn pastilla(c: &C) -> (f32, f32, f32) {
    let dentro = c.d.juntos() && !c.d.islas();
    (if c.d.juntos() { 3.0 } else { 0.0 }, if dentro { 19.0 } else { 22.0 }, if dentro { 4.0 } else { 8.0 })
}

fn bandeja<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let abierta = c.d.panel(c.monitor) == "tray";
    let color = v.color("bandeja", if abierta { c.t.texto } else { c.t.tenue }, 0.18);
    let ancho = if c.d.juntos() { 21.0 } else { 13.0 };
    let encima = v.encima(&Quien::Bandeja);
    let mut p = Pieza::nueva("tray", ancho, move |_, z, x, sitios| {
        z.icono(caja(x, 0.0, ancho, ALTO), if abierta { '\u{f0143}' } else { '\u{f0140}' }, 15.0, color);
        sitios.push(uno(Quien::Bandeja, x, ancho, ALTO));
    });
    p.caliente = encima;
    p.con_fondo = c.d.juntos();
    p.recogida(v, c.d.hay("tray"))
}

// ---- lo que está en marcha

struct Trabajo {
    clase: String,
    v: Value,
    texto: String,
    ancho: f32,
    entero: f32,
    alfa: f32,
    encima: f32,
    tono: Color32,
}

fn trabajos<'a>(c: &C<'a>, v: &mut Vista, nombre: &str, clases: &[&str]) -> Pieza<'a> {
    let (t, juntos) = (c.t, c.d.juntos());
    let (lado, alto, redondeo) = pastilla(c);
    let l = letra(12.0, t.texto).de(Peso::Medio);
    let mut todos = Vec::new();
    let mut graba = false;
    for clase in clases {
        let Some((mios, sigue)) = c.d.trabajos.get(*clase) else { continue };
        let Some(uno) = mios.first() else { continue };
        let detalle = uno["detail"].as_str().unwrap_or("");
        let parte = uno["frac"].as_f64().unwrap_or(-1.0);
        let texto = match *clase {
            "download" if mios.len() > 1 => format!("{} descargas", mios.len()),
            "download" => detalle.split("  ·  ").next().unwrap_or("").to_owned(),
            "updates" if parte >= 0.0 => format!("{:.0}%", parte * 100.0),
            "updates" => "Actualizando".into(),
            _ => detalle.to_owned(),
        };
        let entero = 14.0 + 6.0 + c.z.mide_cifras(&texto, l).ceil() + 1.0 + 12.0;
        let ancho = v.anim.hacia(("trabajo", *clase), if *sigue { entero } else { 0.0 }, 0.18, Curva::Llegar);
        let alfa = v.anim.hacia(("trabajo se ve", *clase), *sigue as u8 as f32, 0.18, Curva::Salir);
        if ancho < 0.5 {
            continue;
        }
        graba |= *clase == "recorder" && *sigue;
        let encima = v.encima(&Quien::Trabajo((*clase).into()));
        let encima = v.anim.hacia(("trabajo encima", *clase), encima as u8 as f32, 0.16, Curva::Salir);
        let tono = match uno["tone"].as_str() {
            Some("error") => t.error,
            Some("good") => t.bien(),
            _ => t.acento,
        };
        todos.push(Trabajo { clase: (*clase).into(), v: uno.clone(), texto, ancho, entero, alfa, encima, tono });
    }
    let hay = clases.iter().any(|k| c.d.trabajos.get(*k).is_some_and(|t| t.1));
    // Los trabajos ya se recogen: lo de alrededor va con ellos, sin recogerlo todo otra vez.
    let parte = v.anim.hacia(("recoge", nombre), hay as u8 as f32, 0.18, Curva::Llegar);
    let alfa = v.anim.hacia(("funde", nombre), hay as u8 as f32, 0.18, Curva::Salir);
    let mide = todos.iter().map(|t| t.ancho).sum::<f32>() + 4.0 * parte;
    let lado = lado * parte;
    let de = |a: f32, b: f32| if graba { con_alfa(t.error, a) } else { con_alfa(t.texto, b) };
    let fondo = v.color("trabajos", de(0.14, 0.07), 0.18);
    let filo = v.color("filo de los trabajos", de(0.32, 0.12), 0.18);
    let e = v.anim.hacia("trabajos", if hay { 1.0 } else { 0.8 }, 0.3, Curva::Pasarse(1.6));
    let mut p = Pieza::nueva(nombre, mide + parte * if juntos { 6.0 } else { 3.0 }, move |c, z, x, sitios| {
        let r = caja(x + lado, (ALTO - alto) / 2.0, mide, alto);
        let ze = z.escalada(r.center(), e);
        ze.rect(r, redondeo, fondo);
        ze.borde(r, redondeo, 1.0, filo);
        let mut en = r.left() + 2.0;
        for u in todos {
            let hueco = caja(en, r.top() + 2.0, u.ancho, alto - 4.0);
            let zt = ze.opaca(u.alfa);
            let zt = if u.ancho < u.entero - 0.5 { zt.recortada(caja(en, 0.0, u.ancho, ALTO)) } else { zt };
            zt.rect(hueco, (redondeo - 2.0).max(2.0), con_alfa(c.t.texto, 0.12 * u.encima));
            let parado = u.v["paused"] == true;
            let zt = zt.opaca(if parado { 0.6 } else { 1.0 });
            anillo(c, &zt, pos2(en + 13.0, MEDIO), &u, parado);
            zt.cifras(caja(en + 26.0, 0.0, 400.0, ALTO), Align::Min, &u.texto, l);
            let ancla = caja(r.left(), r.top(), mide, alto);
            sitios.push(Lugar { quien: Quien::Trabajo(u.clase), r: caja(en, 0.0, u.ancho, ALTO), ancla });
            en += u.ancho;
        }
    });
    p.con_fondo = false;
    (p.parte, p.alfa) = (parte, alfa);
    p
}

/// Un anillo que se llena; grabando, un punto que con el ratón encima es el cuadrado de parar.
fn anillo(c: &C, z: &Zona, centro: egui::Pos2, u: &Trabajo, parado: bool) {
    let parte = u.v["frac"].as_f64().unwrap_or(-1.0) as f32;
    let graba = u.clase == "recorder";
    z.aro(centro, 7.0, 2.0, if graba { con_alfa(u.tono, 0.35) } else { c.t.linea() });
    z.arco(centro, 6.0, 2.0, parte.clamp(0.0, 1.0), u.tono);
    if graba {
        z.rect(Rect::from_center_size(centro, vec2(6.0, 6.0)), 3.0 - 1.5 * u.encima, u.tono);
    } else if parado {
        for x in [-1.5, 1.5] {
            z.rect(Rect::from_center_size(centro + vec2(x, 0.0), vec2(1.5, 5.0)), 0.0, c.t.texto);
        }
    } else if u.clase == "power" || parte < 0.0 {
        let suyo = u.v["glyph"].as_str().and_then(|s| s.chars().next()).filter(|_| u.clase == "power");
        z.icono(Rect::from_center_size(centro, vec2(9.0, 9.0)), suyo.unwrap_or('\u{f0045}'), 9.0, c.t.texto);
    }
}

// ---- Claude

fn claude<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (d, t, ahora) = (c.d, c.t, c.ahora);
    let como = d.texto("claude", "state").to_owned();
    let hay = d.hay("claude");
    let usado = d.de("claude")["used"].as_f64().unwrap_or(-1.0) as f32;
    let llama = como == "waiting" || como == "done";
    // A pasos y no moviéndose siempre: eso volvería a pintar la barra sin parar.
    let cada = if como == "busy" { 0.32 } else { 2.6 };
    let mut paso = 0;
    let mut sube = 0.0;
    if hay && (como == "busy" || como == "waiting") {
        paso = (ahora / cada) as u64;
        v.no_mas_tarde((paso + 1) as f64 * cada);
        let t = (ahora % cada) as f32;
        if como == "waiting" && t < 0.56 {
            v.anim.sigue = true;
            let t = t % 0.28;
            sube = if t < 0.13 {
                4.0 * (1.0 - (1.0 - t / 0.13).powi(2))
            } else {
                4.0 * (1.0 - ((t - 0.13) / 0.15).powi(2))
            };
        }
    }
    let desde = d.de("claude")["since"].as_f64().unwrap_or(0.0);
    let minutos = if como == "busy" && desde > 0.0 { ((ms() - desde) / 60000.0).max(0.0) as u64 } else { 0 };
    let dice = match como.as_str() {
        "waiting" => "Te espera".to_owned(),
        "done" => "Terminó".to_owned(),
        _ if minutos > 0 => format!("{minutos} min"),
        _ => String::new(),
    };
    let tono = |normal: Color32| match usado {
        n if n >= 95.0 => t.error,
        n if n >= 80.0 => t.ojo(),
        _ => normal,
    };
    let (peso, color) = if llama { (Peso::Fuerte, t.texto) } else { (Peso::Medio, t.tenue) };
    let mut textos = vec![(dice, letra(12.0, color).de(peso))];
    if usado >= 0.0 {
        textos.push((format!("{usado:.0}%"), letra(12.0, tono(t.texto)).fuerte()));
    }
    let sesiones = d.numero("claude", "count");
    if sesiones > 1.0 {
        textos.push((format!("×{sesiones}"), letra(11.0, t.tenue)));
    }
    textos.retain(|t| !t.0.is_empty());
    let textos: Vec<_> = textos.into_iter().map(|(s, l)| (c.z.mide_cifras(&s, l), s, l)).collect();
    let camino = usado >= 0.0;
    let bicho = if camino { 88.0 } else { 24.0 };
    let ancho = 14.0 + bicho + textos.iter().map(|t| t.0 + 6.0).sum::<f32>();
    let va = v.anim.hacia("claude", usado.max(0.0) / 100.0, 0.6, Curva::Salir);
    let despierto = v.anim.hacia("claude despierto", if como == "idle" { 0.55 } else { 1.0 }, 0.18, Curva::Salir);
    let naranja = tono(NARANJA);
    let encima = v.encima(&Quien::Claude);
    let tinte = (como == "waiting").then_some(NARANJA);
    let mut p = Pieza::nueva("claude", ancho, move |c, z, x, sitios| {
        // En píxeles enteros, que está hecho de cuadraditos.
        let (a, y) = ((x + 7.0).round(), 6.0);
        if camino {
            Camino { r: caja(a, y, 88.0, 22.0), px: 2.0, anda: true, reloj: None }.pintar(z, c.t, va, naranja);
        }
        let en = if camino { (12.0 + va.clamp(0.0, 1.0) * 59.0).round() - 12.0 } else { 0.0 };
        mascota(&z.opaca(despierto), [a + en, y + 4.0 - sube.round()], 2.0, &como, paso);
        let mut en = x + 7.0 + bicho + 6.0;
        for (mide, s, l) in &textos {
            z.cifras(caja(en, 0.0, *mide, ALTO), Align::Min, s, *l);
            en += mide + 6.0;
        }
        sitios.push(uno(Quien::Claude, x, ancho, CHIP));
    });
    (p.caliente, p.tinte) = (encima, tinte);
    p.medida(v).recogida(v, hay)
}

/// Un camino hasta una bandera: lo andado, y lo que queda en puntos.
pub struct Camino {
    pub r: Rect,
    /// Lo que mide un cuadradito de la mascota; lo demás va con él.
    pub px: f32,
    /// Lleva la mascota encima: lo andado llega hasta el medio de ella.
    pub anda: bool,
    /// Una marca con el tiempo que ha pasado.
    pub reloj: Option<f32>,
}

impl Camino {
    fn grueso(&self) -> f32 {
        (self.px * 0.8).round().max(1.0)
    }
    fn tela(&self) -> f32 {
        (self.px * 0.55).round().max(1.0)
    }
    fn medio(&self) -> f32 {
        if self.anda { 6.0 * self.px } else { 0.0 }
    }
    pub fn suelo(&self) -> f32 {
        self.r.bottom() - self.grueso() - if self.reloj.is_some() { 6.0 } else { 2.0 }
    }
    /// Hasta dónde llega esa parte, de 0 a 1.
    pub fn en(&self, parte: f32) -> f32 {
        let meta = self.r.width() - self.medio() - 5.0 * self.tela();
        self.r.left() + (self.medio() + parte.clamp(0.0, 1.0) * (meta - self.medio())).round()
    }

    pub fn pintar(&self, z: &Zona, t: &Tinta, va: f32, tono: Color32) {
        let (x, suelo, grueso, tela) = (self.r.left(), self.suelo(), self.grueso(), self.tela());
        let (aqui, bandera) = (self.en(va), self.r.right() - 5.0 * tela);
        let cada = grueso * 4.0;
        let puntos = (0..(self.r.width() / cada).ceil() as u32).map(|i| x + i as f32 * cada);
        for p in puntos.filter(|p| *p > aqui && *p < bandera - 2.0 * grueso) {
            z.rect(caja(p, suelo, grueso, grueso), 0.0, con_alfa(t.texto, 0.38));
        }
        z.rect(caja(x, suelo, aqui - x, grueso), grueso / 2.0, tono);
        let color = con_alfa(t.texto, 0.85);
        let arriba = suelo + grueso - 8.0 * tela;
        z.rect(caja(bandera, arriba, tela, 8.0 * tela), 0.0, color);
        for (i, a) in [4.0, 3.0, 3.0, 4.0].into_iter().enumerate() {
            z.rect(caja(bandera + tela, arriba + i as f32 * tela, a * tela, tela), 0.0, color);
        }
        if let Some(r) = self.reloj {
            z.rect(caja(self.en(r) - 1.0, suelo + grueso / 2.0 - 7.0, 2.0, 14.0), 1.0, t.texto);
        }
    }
}

/// La de Claude Code, en 12 × 7 cuadraditos de `px`. Anda si trabaja; dormida, solo se le ve media parte de los ojos.
pub fn mascota(z: &Zona, [x, y]: [f32; 2], px: f32, como: &str, paso: u64) {
    let pies = match (como, paso % 2) {
        ("busy", 1) => "..X....X....",
        ("busy", _) => "....X....X..",
        _ => "..X.X..X.X..",
    };
    let ojos = if como == "idle" { "..XXXXXXXX.." } else { "..XeXXXXeX.." };
    let filas = ["..XXXXXXXX..", "..XXXXXXXX..", ojos, "XXXeXXXXeXXX", "XXXXXXXXXXXX", "..XXXXXXXX..", pies];
    for (j, fila) in filas.iter().enumerate() {
        // Los seguidos, de una pieza: así no asoman rayas entre ellos.
        let mut i = 0;
        for tramo in fila.split_inclusive(|c| c != 'X') {
            let n = tramo.chars().filter(|c| *c == 'X').count();
            if n > 0 {
                z.rect(caja(x + px * i as f32, y + px * j as f32, px * n as f32, px), 0.0, NARANJA);
            }
            i += tramo.len();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_velocidad_ocupa_casi_siempre_lo_mismo() {
        let casos =
            [(0.0, "0 B/s"), (1200.0, "1.2 KB/s"), (50_000.0, "49 KB/s"), (1_023_500.0, "1.0 MB/s"), (3e7, "29 MB/s")];
        for (n, s) in casos {
            assert_eq!(ritmo(n), s);
        }
    }
}
