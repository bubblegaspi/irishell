//! El panel de la campana: las notificaciones guardadas, por días y con una tarjeta por conversación o por app. Se buscan,
//! se quitan, se dejan para más tarde y se va a la ventana de la app.

use crate::animar::{Animar, Curva, MEDIO};
use crate::apps::{App, LOGO_DE_CLAUDE};
use crate::campana::{Campana, Guardada};
use crate::campo::Campo;
use crate::color::{con_alfa, entre};
use crate::entrada::{Entrada, Tecla};
use crate::escritorio::{Escritorio, Ventana};
use crate::fotos::Fotos;
use crate::marcas::{self, Estilo, Tramo};
use crate::nota::Nota;
use crate::reloj;
use crate::tema::Tinta;
use crate::zona::{Letra, Peso, Rico, Zona, caja, cubrir, letra};
use egui::{Align, Color32, Pos2, Rect, pos2, vec2};
use std::collections::HashSet;

pub const ANCHO: f32 = 424.0;
/// Lo que ocupa como mucho además de la lista.
pub const FUERA: f32 = 200.0;
/// La parte de la pantalla que puede ocupar la lista.
pub const PARTE: f32 = 0.62;
const DENTRO: f32 = 14.0;
const REDONDO: f32 = 10.0;
const ENTRE: f32 = 8.0;
/// Lo que corre la lista con cada paso de la rueda.
const PASO: f32 = 96.0;
const CORRER: f32 = 0.22;
/// Los mensajes que se ven de una tarjeta abierta, además del último.
const FILAS: usize = 30;
/// «Más tarde», en segundos.
const TARDE: f64 = 3600.0;

/// Lo que hay que hacer fuera.
#[derive(Clone, PartialEq, Debug)]
pub enum Haz {
    /// Ir a esa ventana.
    Foco(u64),
    /// Abrir esa app.
    Abrir(String),
    /// Con qué se reconoce, cómo se llama, y si se calla o se deja de callar.
    Callar(String, String, bool),
    NoMolestar,
    Cerrar,
}

/// Lo que se puede pulsar.
#[derive(Clone, PartialEq, Debug)]
enum Que {
    NoMolestar,
    Limpiar,
    Buscar,
    Vaciar,
    Solo(String),
    /// La tarjeta entera: ir a la ventana.
    Tarjeta(String),
    Quitar(Vec<u64>),
    Abrir(String),
    Ir(String),
    Tarde(Vec<u64>),
    Callar(String, String, bool),
    Deshacer,
}

/// Una tarjeta.
struct Grupo<'a> {
    clave: String,
    /// El rótulo de su día, si es la primera de él.
    dia: &'static str,
    /// La más nueva, la primera.
    items: Vec<&'a Guardada>,
}

impl Grupo<'_> {
    fn nota(&self) -> &Nota {
        &self.items[0].nota
    }
    fn series(&self) -> Vec<u64> {
        self.items.iter().map(|g| g.serie).collect()
    }
}

/// Una de las de la fila de apps.
struct Ficha {
    clave: String,
    nombre: String,
    marca: Option<&'static App>,
    icono: Option<String>,
    cuantas: usize,
}

/// Lo que hay fuera y hace falta para pintarla.
pub struct Con<'a> {
    pub caras: &'a Fotos,
    pub escritorio: &'a Escritorio,
    /// La app instalada que se llama así, y cómo se llama para quien la lee.
    pub instalada: &'a dyn Fn(&str) -> Option<(String, String)>,
    /// Está silenciada.
    pub muda: &'a dyn Fn(&str) -> bool,
}

#[derive(Default)]
pub struct Lista {
    anim: Animar,
    campo: Campo,
    /// Solo las de una app.
    solo: String,
    abiertas: HashSet<String>,
    /// Hasta dónde se ha corrido la lista, y la fila de las apps.
    baja: f32,
    corre: f32,
    zonas: Vec<(Rect, Que)>,
    /// Lo que ocupa el panel en su ventana.
    pub sitio: Option<Rect>,
    /// Las imágenes que han hecho falta.
    pub fotos: HashSet<String>,
    haz: Vec<Haz>,
    pub pega: bool,
}

pub struct Pintada {
    pub espera: Option<f64>,
    pub encima: bool,
}

/// Sin tildes ni mayúsculas, para buscar.
fn llano(s: &str) -> String {
    let c = s.chars().flat_map(char::to_lowercase).map(|c| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    });
    c.collect()
}

pub fn hace(ts: f64, ahora: f64) -> String {
    match ((ahora - ts) / 60_000.0).floor() as i64 {
        ..1 => "ahora".into(),
        m @ ..60 => format!("hace {m} min"),
        m @ ..1440 => format!("hace {} h", m / 60),
        m => format!("hace {} d", m / 1440),
    }
}

/// La ventana de quien la mandó.
pub fn ventana<'a>(e: &'a Escritorio, n: &Nota) -> Option<&'a Ventana> {
    if n.conocida.is_some_and(App::es_claude) {
        let suya = e.ventanas.iter().find(|v| !v.titulo.is_empty() && n.titulo.ends_with(&v.titulo));
        return suya.or_else(|| e.ventanas.iter().find(|v| v.clase == "kitty"));
    }
    let nombres = [n.cruda.app.as_str(), n.conocida.map_or("", |a| a.nombre)].map(str::to_lowercase);
    e.ventanas.iter().find(|v| {
        let clase = v.clase.to_lowercase();
        !clase.is_empty() && nombres.iter().any(|n| !n.is_empty() && clase.contains(n.as_str()))
    })
}

/// Las tarjetas que tocan, y las apps que hay.
fn agrupar<'a>(c: &'a Campana, busca: &str, solo: &str) -> (Vec<Grupo<'a>>, Vec<Ficha>) {
    let busca = llano(busca.trim());
    let hoy = reloj::hoy();
    let mut dias: [Vec<Grupo<'a>>; 4] = Default::default();
    let mut fichas: Vec<Ficha> = Vec::new();
    for g in &c.guardadas {
        let n = &g.nota;
        if !busca.is_empty() {
            let todo = format!("{} {} {}", n.titulo, marcas::plano(&n.cuerpo), n.cruda.app);
            if !llano(&todo).contains(&busca) {
                continue;
            }
        }
        let clave = n.clave();
        match fichas.iter_mut().find(|f| f.clave == clave) {
            Some(f) => f.cuantas += 1,
            None => fichas.push(Ficha {
                clave: clave.into(),
                nombre: n.nombre().into(),
                marca: n.conocida,
                icono: n.icono.clone(),
                cuantas: 1,
            }),
        }
        if !solo.is_empty() && clave != solo {
            continue;
        }
        let dia = match (hoy - g.ts) / 86_400_000.0 {
            ..=0.0 => 0,
            ..=1.0 => 1,
            ..=6.0 => 2,
            _ => 3,
        };
        let clave = format!("{dia}|{}", n.grupo);
        match dias[dia].iter_mut().find(|x| x.clave == clave) {
            Some(x) => x.items.push(g),
            None => dias[dia].push(Grupo { clave, dia: "", items: vec![g] }),
        }
    }
    const ROTULOS: [&str; 4] = ["Hoy", "Ayer", "Esta semana", "Antes"];
    for (d, r) in dias.iter_mut().zip(ROTULOS) {
        if let Some(g) = d.first_mut() {
            g.dia = r;
        }
    }
    (dias.into_iter().flatten().collect(), fichas)
}

impl Lista {
    /// Se acaba de abrir, o de cerrar.
    pub fn empezar(&mut self) {
        *self = Self::default();
    }

    pub fn haz(&mut self) -> Vec<Haz> {
        std::mem::take(&mut self.haz)
    }

    pub fn pegar(&mut self, s: &str) {
        self.campo.poner(s);
        self.baja = 0.0;
    }

    fn teclas(&mut self, e: &Entrada, ahora: f64) {
        for t in &e.teclas {
            match t.cual {
                Tecla::Escape if self.campo.texto.is_empty() => self.haz.push(Haz::Cerrar),
                Tecla::Escape => self.campo.vaciar(),
                Tecla::Aceptar if t.texto != " " => {}
                Tecla::Letra('v') if t.control => self.pega = true,
                _ => self.campo.tecla(t, ahora),
            }
            self.baja = 0.0;
        }
    }

    fn raton(&mut self, e: &Entrada, c: &mut Campana, ahora: f64) {
        let en = |z: &[(Rect, Que)], p: Pos2| z.iter().rev().find(|z| z.0.contains(p)).map(|z| z.1.clone());
        for p in &e.medios {
            // En la tarjeta o en lo que lleve encima.
            let suya = self.zonas.iter().rev().filter(|z| z.0.contains(*p));
            let clave = suya.filter_map(|z| if let Que::Tarjeta(k) = &z.1 { Some(k.clone()) } else { None }).next();
            if let Some(k) = clave {
                let (grupos, _) = agrupar(c, &self.campo.texto, &self.solo);
                let series = grupos.iter().find(|g| g.clave == k).map(Grupo::series).unwrap_or_default();
                c.quitar(&series, ahora);
            }
        }
        for p in &e.clics {
            let Some(que) = en(&self.zonas, *p) else { continue };
            match que {
                Que::NoMolestar => self.haz.push(Haz::NoMolestar),
                Que::Limpiar => {
                    let (grupos, _) = agrupar(c, &self.campo.texto, &self.solo);
                    let todas: Vec<u64> = grupos.iter().flat_map(Grupo::series).collect();
                    c.quitar(&todas, ahora);
                }
                Que::Buscar => {}
                Que::Vaciar => self.campo.vaciar(),
                Que::Solo(k) => {
                    self.solo = if self.solo == k { String::new() } else { k };
                    self.baja = 0.0;
                }
                Que::Quitar(v) => c.quitar(&v, ahora),
                Que::Tarde(v) => c.mas_tarde(&v, TARDE, ahora),
                Que::Abrir(k) => {
                    if !self.abiertas.remove(&k) {
                        self.abiertas.insert(k);
                    }
                }
                Que::Callar(k, n, si) => self.haz.push(Haz::Callar(k, n, si)),
                Que::Deshacer => c.deshacer(ahora),
                // A dónde se va lo dice quien pinta, que es quien sabe qué ventanas hay.
                Que::Tarjeta(d) | Que::Ir(d) => {
                    let ir = self.zonas.iter().find_map(|z| match &z.1 {
                        Que::Ir(k) if k.starts_with(&format!("{d}\u{0}")) || *k == d => Some(k.clone()),
                        _ => None,
                    });
                    let Some((_, a)) = ir.as_deref().and_then(|k| k.split_once('\u{0}')) else { continue };
                    match a.strip_prefix("0x").and_then(|a| u64::from_str_radix(a, 16).ok()) {
                        Some(v) => self.haz.push(Haz::Foco(v)),
                        // La tarjeta solo lleva a una ventana abierta; para abrir la app está el botón.
                        None if d.contains('\u{0}') => self.haz.push(Haz::Abrir(a.to_owned())),
                        None => continue,
                    }
                    self.haz.push(Haz::Cerrar);
                }
            }
        }
    }

    pub fn pintar(&mut self, z: &Zona, t: &Tinta, e: &Entrada, (c, con): (&mut Campana, &Con), ahora: f64) -> Pintada {
        self.anim.empezar(ahora);
        self.fotos.clear();
        self.teclas(e, ahora);
        self.raton(e, c, ahora);
        let (mut grupos, mut fichas) = agrupar(c, &self.campo.texto, &self.solo);
        if !self.solo.is_empty() && !fichas.iter().any(|f| f.clave == self.solo) {
            // Se ha ido la última de esa app.
            self.solo.clear();
            (grupos, fichas) = agrupar(c, &self.campo.texto, "");
        }
        let tope_lista = (z.todo.height() - FUERA).max(120.0);
        let x = 0.0;
        let ancho = ANCHO - 2.0 * DENTRO;
        let mut p = Pluma {
            z: z.clone(),
            t,
            con,
            anim: &mut self.anim,
            raton: e.raton,
            zonas: Vec::new(),
            fotos: &mut self.fotos,
            recorte: z.todo,
            pinta: false,
            ya: reloj::ms(),
        };

        // Primero se mide: el fondo va debajo y tiene que saber cuánto ocupa todo.
        let hay = !c.guardadas.is_empty();
        let con_fichas = fichas.len() > 1;
        let altos: Vec<f32> = grupos
            .iter()
            .enumerate()
            .map(|(i, g)| p.tarjeta(g, pos2(0.0, 0.0), ancho, 0.0, i == 0, self.abiertas.contains(&g.clave)))
            .collect();
        let detras = |g: &Grupo| {
            let abierta = self.abiertas.contains(&g.clave);
            if abierta { 0 } else { (g.items.len() - 1).min(2) }
        };
        let rotulo = |g: &Grupo| if g.dia.is_empty() { 0.0 } else { 24.0 };
        let mut entera = 0.0;
        for (g, a) in grupos.iter().zip(&altos) {
            entera += rotulo(g) + a + 5.0 * detras(g) as f32 + ENTRE;
        }
        entera = (entera - ENTRE).max(0.0);
        let se_ve = entera.min(tope_lista);
        let mut alto = DENTRO + 22.0;
        alto += if hay { 10.0 + 28.0 } else { 10.0 + 98.0 };
        alto += if con_fichas { 36.0 } else { 0.0 };
        alto += if hay && grupos.is_empty() { 38.0 } else { 0.0 };
        alto += if grupos.is_empty() { 0.0 } else { 10.0 + se_ve };
        alto += if c.ida().is_some() { 50.0 } else { 0.0 };
        alto += DENTRO;
        let alto_ya = p.anim.hacia("alto", alto, MEDIO, Curva::Salir);
        let r = caja(x, 0.0, ANCHO, alto_ya);
        z.superficie(r, REDONDO, t.colgante(), t.linea());
        p.z = z.recortada(r);
        p.recorte = r;
        p.pinta = true;

        // La cabecera.
        let (x, mut y) = (x + DENTRO, DENTRO);
        p.z.texto(caja(x, y, 200.0, 22.0), Align::Min, "Notificaciones", letra(15.0, t.texto).de(Peso::Grueso));
        let mut fin = x + ancho;
        if !grupos.is_empty() {
            fin -= p.ficha("Limpiar", false, fin, y, Que::Limpiar) + 6.0;
        }
        p.ficha("No molestar", c.callada(), fin, y, Que::NoMolestar);
        y += 22.0 + 10.0;

        if hay {
            let r = caja(x, y, ancho, 28.0);
            p.z.rect(r, 8.0, t.sutil());
            p.z.borde(r, 8.0, 1.0, con_alfa(t.tenue, if self.campo.texto.is_empty() { 0.0 } else { 1.0 }));
            p.zona(r, Que::Buscar);
            p.z.icono(caja(x + 9.0, y, 12.0, 28.0), '\u{f0349}', 12.0, t.tenue);
            let dentro = caja(x + 30.0, y, ancho - 60.0, 28.0);
            self.campo.pintar(&p.z, dentro, letra(12.0, t.texto), ("Buscar", t.tenue), true, ahora);
            if !self.campo.texto.is_empty() {
                let r = caja(r.right() - 28.0, y, 28.0, 28.0);
                p.z.icono(r, '\u{f0156}', 12.0, if p.sobre(r) { t.texto } else { t.tenue });
                p.zona(r, Que::Vaciar);
            }
            y += 28.0;
        } else {
            p.z.icono(caja(x, y + 22.0, ancho, 34.0), '\u{f009a}', 34.0, con_alfa(t.tenue, 0.73));
            p.z.texto(caja(x, y + 64.0, ancho, 16.0), Align::Center, "Estás al día", letra(12.0, t.tenue));
            y += 98.0;
        }

        // Una por app.
        if con_fichas {
            y += 10.0;
            let fila = caja(x, y, ancho, 26.0);
            let todas = fichas.iter().map(|f| f.cuantas).sum();
            let primera =
                Ficha { clave: String::new(), nombre: "Todas".into(), marca: None, icono: None, cuantas: todas };
            fichas.insert(0, primera);
            let anchos: Vec<f32> = fichas.iter().map(|f| p.mide_app(f, f.clave == self.solo)).collect();
            let entera = anchos.iter().sum::<f32>() + 6.0 * (anchos.len() - 1) as f32;
            if e.rueda != 0.0 && e.raton.is_some_and(|m| fila.contains(m)) {
                self.corre -= e.rueda * 60.0;
            }
            self.corre = self.corre.clamp(0.0, (entera - ancho).max(0.0));
            let mut en = x - p.anim.hacia("corre", self.corre, CORRER, Curva::Salir);
            let (z, recorte) = (p.z.clone(), p.recorte);
            (p.z, p.recorte) = (z.recortada(fila), recorte.intersect(fila));
            for (f, a) in fichas.iter().zip(anchos) {
                p.app(f, caja(en, y, a, 26.0), f.clave == self.solo);
                en += a + 6.0;
            }
            (p.z, p.recorte) = (z, recorte);
            y += 26.0;
        }

        if hay && grupos.is_empty() {
            p.z.texto(caja(x, y + 10.0, ancho, 28.0), Align::Min, "Sin resultados", letra(12.0, t.tenue));
            y += 38.0;
        }

        // La lista.
        if !grupos.is_empty() {
            y += 10.0;
            let hueco = caja(x, y, ancho, se_ve);
            if e.rueda != 0.0 && e.raton.is_some_and(|m| hueco.contains(m)) {
                self.baja -= e.rueda * PASO;
            }
            self.baja = self.baja.clamp(0.0, (entera - se_ve).max(0.0));
            let baja = p.anim.hacia("baja", self.baja, CORRER, Curva::Salir);
            let (z, recorte) = (p.z.clone(), p.recorte);
            (p.z, p.recorte) = (z.recortada(hueco), recorte.intersect(hueco));
            let mut hasta = 0.0;
            for (i, (g, a)) in grupos.iter().zip(&altos).enumerate() {
                // Al quitar o abrir una, las demás van a su sitio.
                let arriba = y - baja + p.anim.hacia((&g.clave, "y"), hasta, MEDIO, Curva::Salir);
                let a_ya = p.anim.hacia((&g.clave, "alto"), *a, MEDIO, Curva::Salir);
                hasta += rotulo(g) + a + 5.0 * detras(g) as f32 + ENTRE;
                let fin = arriba + rotulo(g) + a_ya.max(*a) + 10.0;
                if fin < hueco.top() || arriba > hueco.bottom() {
                    continue; // no se ve
                }
                if !g.dia.is_empty() {
                    let l = letra(11.0, t.tenue).fuerte();
                    p.z.texto(caja(x, arriba - 3.0, ancho, 24.0), Align::Min, g.dia, l);
                }
                let arriba = arriba + rotulo(g);
                p.detras(g, pos2(x, arriba + a_ya), ancho, detras(g));
                p.tarjeta(g, pos2(x, arriba), ancho, a_ya, i == 0, self.abiertas.contains(&g.clave));
            }
            (p.z, p.recorte) = (z, recorte);
            y += se_ve;
        }

        if let Some(s) = c.ida() {
            y += 10.0;
            let r = caja(x, y, ancho, 40.0);
            p.z.rect(r, REDONDO, t.encima());
            p.z.texto(caja(x + 14.0, y, ancho - 120.0, 40.0), Align::Min, s, letra(12.0, t.texto));
            p.ficha("Deshacer", true, r.right() - 9.0, y + 9.0, Que::Deshacer);
        }

        self.zonas = std::mem::take(&mut p.zonas);
        self.sitio = Some(caja(r.left(), r.top(), r.width(), alto));
        let encima = e.raton.is_some_and(|m| {
            let z = self.zonas.iter().rev().find(|z| z.0.contains(m));
            z.is_some_and(|z| match &z.1 {
                Que::Buscar => false,
                Que::Tarjeta(k) => {
                    self.zonas.iter().any(|z| matches!(&z.1, Que::Ir(d) if d.starts_with(&format!("{k}\u{0}0x"))))
                }
                _ => true,
            })
        });
        // Lo que se ha pulsado se ve ya, sin esperar a que se mueva el ratón.
        let toca = !e.clics.is_empty() || !e.medios.is_empty() || !e.teclas.is_empty();
        let espera = if self.anim.sigue || toca { ahora } else { self.campo.parpadea(ahora) };
        Pintada { espera: Some(espera), encima }
    }
}

struct Pluma<'a> {
    z: Zona,
    t: &'a Tinta,
    con: &'a Con<'a>,
    anim: &'a mut Animar,
    raton: Option<Pos2>,
    zonas: Vec<(Rect, Que)>,
    fotos: &'a mut HashSet<String>,
    /// Lo que se ve: fuera no se puede pulsar.
    recorte: Rect,
    /// Sin esto, solo mide.
    pinta: bool,
    /// En milisegundos, para decir hace cuánto llegó cada una.
    ya: f64,
}

impl Pluma<'_> {
    fn sobre(&self, r: Rect) -> bool {
        let r = r.intersect(self.recorte);
        self.raton.is_some_and(|p| r.contains(p))
    }

    fn zona(&mut self, r: Rect, que: Que) {
        let r = r.intersect(self.recorte);
        if self.pinta && r.is_positive() {
            self.zonas.push((r, que));
        }
    }

    fn foto(&mut self, cual: &str) -> Option<&crate::fotos::Foto> {
        if !self.fotos.contains(cual) {
            self.fotos.insert(cual.to_owned());
        }
        self.con.caras.ver(cual)
    }

    /// Un botón pequeño que acaba en `fin`. Devuelve lo que ocupa.
    fn ficha(&mut self, s: &str, puesta: bool, fin: f32, y: f32, que: Que) -> f32 {
        let t = self.t;
        let ancho = self.z.mide(s, letra(11.0, t.texto)).ceil() + 16.0;
        let r = caja(fin - ancho, y, ancho, 22.0);
        let sobre = self.sobre(r);
        let c = self.anim.si((s, "sobre"), sobre, 0.1);
        let p = self.anim.si((s, "puesta"), puesta, 0.1);
        self.z.rect(r, 8.0, entre(entre(t.sutil(), t.encima(), c), t.acento, p));
        let l = letra(11.0, if puesta { t.en_acento } else { t.texto });
        self.z.texto(r, Align::Center, s, l);
        self.zona(r, que);
        ancho
    }

    fn rotulo_de_app(f: &Ficha, puesta: bool) -> String {
        if f.clave.is_empty() || puesta { format!("{}  {}", f.nombre, f.cuantas) } else { f.cuantas.to_string() }
    }

    fn mide_app(&mut self, f: &Ficha, puesta: bool) -> f32 {
        let l = letra(11.0, self.t.texto).fuerte();
        let texto = self.z.mide(&Self::rotulo_de_app(f, puesta), l).ceil();
        let a = if f.clave.is_empty() { texto + 20.0 } else { texto + 24.0 + 14.0 };
        self.anim.hacia((&f.clave, "mide"), a, MEDIO, Curva::Salir)
    }

    fn app(&mut self, f: &Ficha, r: Rect, puesta: bool) {
        let t = self.t;
        let sobre = self.sobre(r);
        let c = self.anim.si((&f.clave, "sobre"), sobre, 0.1);
        let p = self.anim.si((&f.clave, "puesta"), puesta, 0.1);
        self.z.rect(r, 13.0, entre(entre(t.sutil(), t.encima(), c), t.acento, p));
        let mut x = r.left() + 10.0;
        if !f.clave.is_empty() {
            let cara = caja(r.left() + 5.0, r.top() + 4.0, 18.0, 18.0);
            let color = if puesta { t.en_acento } else { t.tenue };
            match f.marca {
                Some(a) => self.marca(cara, a),
                None if self.icono(cara.shrink(1.0), f.icono.as_deref()) => {}
                None => self.z.icono(cara, '\u{f009a}', 13.0, color),
            }
            x = r.left() + 29.0;
        }
        let l = letra(11.0, if puesta { t.en_acento } else { t.texto }).fuerte();
        let z = self.z.recortada(r);
        z.texto(caja(x, r.top(), f32::INFINITY, 26.0), Align::Min, &Self::rotulo_de_app(f, puesta), l);
        self.zona(r, Que::Solo(f.clave.clone()));
    }

    /// El logo sobre su color.
    fn marca(&mut self, r: Rect, a: &App) {
        let radio = r.width() / 2.0;
        if a.es_claude() {
            self.z.circulo(r.center(), radio, con_alfa(a.color(), 0.2));
            let lado = r.width() * 0.56;
            self.icono(Rect::from_center_size(r.center(), vec2(lado, lado)), Some(LOGO_DE_CLAUDE));
        } else {
            self.z.circulo(r.center(), radio, a.color());
            self.z.icono(r, a.logo, r.width() * 0.45, Color32::WHITE);
        }
    }

    /// `false` si no hay, o aún no se ha leído.
    fn icono(&mut self, r: Rect, cual: Option<&str>) -> bool {
        let Some((id, p)) = cual.and_then(|c| self.foto(c)).map(|f| (f.nitida.id(), f.nitida.aspect_ratio())) else {
            return false;
        };
        let mide = if p > 1.0 { vec2(r.width(), r.width() / p) } else { vec2(r.height() * p, r.height()) };
        let entera = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        self.z.imagen(Rect::from_center_size(r.center(), mide), 0.0, id, entera, 1.0);
        true
    }

    fn cara(&mut self, r: Rect, n: &Nota) {
        let t = self.t;
        let foto = n.cara.as_deref().and_then(|c| self.foto(c)).map(|f| (f.nitida.id(), f.nitida.aspect_ratio()));
        match (n.conocida, foto) {
            (a, Some((id, p))) => {
                self.z.imagen(r, r.width() / 2.0, id, cubrir(p, 1.0), 1.0);
                if let Some(a) = a {
                    let c = r.max + vec2(4.0 - 10.0, 4.0 - 10.0);
                    self.z.circulo(c, 10.0, t.panel);
                    self.marca(Rect::from_center_size(c, vec2(16.0, 16.0)), a);
                }
            }
            (Some(a), None) => self.marca(r, a),
            (None, None) => {
                self.z.rect(r, 8.0, t.sutil());
                if !self.icono(r.shrink(7.0), n.icono.as_deref()) {
                    self.z.icono(r, '\u{f009a}', 18.0, t.tenue);
                }
            }
        }
    }

    /// El borde de las que hay debajo.
    fn detras(&mut self, g: &Grupo, en: Pos2, ancho: f32, cuantas: usize) {
        for i in 0..cuantas {
            let x = 10.0 * (i + 1) as f32;
            let r = caja(en.x + x, en.y + 5.0 * i as f32, ancho - 2.0 * x, 5.0);
            let z = self.z.recortada(r.intersect(self.recorte));
            let entera = caja(r.left(), r.top() - 20.0, r.width(), 25.0);
            z.rect(entera, REDONDO, con_alfa(self.t.texto, if i == 0 { 0.13 } else { 0.08 }));
            if let Some(a) = g.nota().conocida {
                z.borde(entera, REDONDO, 1.0, con_alfa(a.color(), if i == 0 { 0.35 } else { 0.2 }));
            }
        }
    }

    fn rico(&self, l: Letra, marca: Option<&App>) -> Rico {
        let t = self.t;
        let mencion = marca.map_or(t.texto, |a| a.letra(t.claro));
        Rico { l, enlace: mencion, mencion, tenue: t.tenue, fondo: t.sutil(), tapado: Some(con_alfa(t.texto, 0.28)) }
    }

    /// Una línea de un mensaje de antes; con quién lo dijo, si no es de quien se dice.
    fn linea(n: &Nota, de: Option<&str>) -> Vec<Tramo> {
        let mut v = marcas::en_linea(&n.cuerpo);
        let autor = if n.conocida.is_some() { &n.quien.autor } else { &n.titulo };
        if de != Some(n.titulo.as_str()) {
            v.insert(0, Tramo { texto: format!("{autor}  "), e: Estilo { negrita: true, ..Default::default() } });
        }
        v
    }

    /// Una tarjeta en ese sitio, con ese alto. Devuelve el que necesita.
    fn tarjeta(&mut self, g: &Grupo, en: Pos2, ancho: f32, alto: f32, primera: bool, abierta: bool) -> f32 {
        let (t, n, k) = (self.t, g.nota(), &g.clave);
        let (grande, cuantas) = (abierta || primera, g.items.len());
        let marca = n.conocida;
        let r = caja(en.x, en.y, ancho, alto);
        let antes = (self.z.clone(), self.recorte);
        let sobre = self.pinta && self.sobre(r);
        let hay_etiqueta = cuantas > 1 || !primera && (sobre || abierta);
        let numero = if cuantas > 1 { cuantas.to_string() } else { String::new() };
        let l_numero = letra(11.0, t.texto).fuerte();
        let mide_etiqueta = 12.0 + 10.0 + if cuantas > 1 { self.z.mide(&numero, l_numero).ceil() + 3.0 } else { 0.0 };
        if self.pinta {
            let c = self.anim.si((k, "sobre"), sobre, 0.16);
            self.z.rect(r, REDONDO, entre(t.sutil(), t.encima(), c));
            if let Some(a) = marca {
                let color = a.color();
                let cuanto = if t.claro { 0.11 } else { 0.18 };
                let hasta = 0.7 * r.width();
                let tono = |x: f32| con_alfa(color, cuanto * (1.0 - (x / hasta).clamp(0.0, 1.0)));
                self.z.degradado(r.shrink(1.0), REDONDO - 1.0, hasta, tono);
                self.z.borde(r, REDONDO, 1.0, con_alfa(color, 0.4));
            }
            (self.z, self.recorte) = (antes.0.recortada(r.intersect(antes.1)), antes.1.intersect(r));
            self.zona(r, Que::Tarjeta(k.clone()));
            self.cara(caja(en.x + 12.0, en.y + 12.0, 40.0, 40.0), n);
        }

        // Quién, dónde y cuándo.
        let (x, w) = (en.x + 64.0, ancho - 64.0 - 14.0);
        let mut y = en.y + 12.0;
        let guarda = 24.0 + if hay_etiqueta { mide_etiqueta + 4.0 } else { 0.0 };
        let hace_ = hace(g.items[0].ts, self.ya);
        let l_hace = letra(11.0, t.tenue);
        if self.pinta {
            let (autor, chip) = match marca {
                Some(_) => (n.quien.autor.as_str(), n.quien.chip.as_str()),
                None => (n.titulo.as_str(), n.app.as_str()),
            };
            let l = letra(13.0, t.texto).fuerte();
            let l_chip = letra(11.0, marca.map_or(t.texto, |a| a.letra(t.claro))).de(Peso::Medio);
            let mide_hace = self.z.mide(&hace_, l_hace).ceil();
            let cabe = if chip.is_empty() { 0.0 } else { (self.z.mide(chip, l_chip).ceil() + 15.0).min(150.0) };
            let deja = w - guarda - mide_hace - 8.0 - if cabe > 0.0 { cabe + 8.0 } else { 0.0 };
            let mide = (self.z.mide(autor, l).ceil() + 1.0).min(deja).max(0.0);
            self.z.texto(caja(x, y, mide, 20.0), Align::Min, autor, l);
            if cabe > 0.0 {
                let r = caja(x + mide + 8.0, y + 1.0, cabe, 18.0);
                self.z.rect(r, 9.0, con_alfa(marca.map_or(t.medio(), App::color), 0.26));
                self.z.texto(r.shrink2(vec2(7.0, 0.0)), Align::Min, chip, l_chip);
            }
            self.z.texto(caja(x + w - guarda - mide_hace, y, mide_hace + 1.0, 20.0), Align::Min, &hace_, l_hace);
        }
        y += 20.0;

        if grande {
            let que = if n.es_chat() { "mensajes" } else { "avisos" };
            let son = if cuantas > 1 { format!("{cuantas} {que}") } else { String::new() };
            let debajo: Vec<&str> = [n.quien.lugar.as_str(), &son].into_iter().filter(|s| !s.is_empty()).collect();
            if !debajo.is_empty() {
                y += 2.0;
                if self.pinta {
                    self.z.texto(caja(x, y, w, 14.0), Align::Min, &debajo.join("  ·  "), l_hace);
                }
                y += 14.0;
            }
            if marca.is_some() && !abierta {
                for v in g.items[1..].iter().take(2).rev() {
                    y += 4.0;
                    let como = self.rico(letra(12.0, t.tenue), marca);
                    let v = Self::linea(&v.nota, Some(&n.titulo));
                    y += self.z.rico(pos2(x, y), &v, &como, w, 1, self.pinta).y;
                }
            }
        }
        if !n.cuerpo.is_empty() {
            y += 4.0;
            let como = self.rico(letra(12.0, t.texto), marca);
            // Lo que no es algo escrito lleva su icono.
            let hueco = if n.signo.is_some() { 20.0 } else { 0.0 };
            if let Some(s) = n.signo.filter(|_| self.pinta) {
                self.z.icono(caja(x, y, 14.0, 15.0), s, 13.0, marca.map_or(t.texto, |a| a.letra(t.claro)));
            }
            let (v, filas) = if grande { (n.cuerpo.clone(), 4) } else { (marcas::en_linea(&n.cuerpo), 1) };
            y += self.z.rico(pos2(x + hueco, y), &v, &como, w - hueco, filas, self.pinta).y;
        }

        // Las demás, una a una.
        if abierta && cuantas > 1 {
            y += 6.0;
            if self.pinta {
                self.z.rect(caja(x, y, w, 1.0), 0.0, t.linea());
            }
            y += 3.0;
            for v in g.items[1..].iter().take(FILAS) {
                if self.pinta {
                    let fila = caja(x, y, w, 24.0);
                    let sobre = self.sobre(fila);
                    let como = self.rico(letra(12.0, t.cuerpo()), marca);
                    let de = if n.es_chat() { None } else { Some(n.titulo.as_str()) };
                    let linea = Self::linea(&v.nota, de);
                    self.z.rico(pos2(x, y + 4.0), &linea, &como, w - 74.0, 1, true);
                    if sobre {
                        self.cruz(caja(fila.right() - 20.0, y, 24.0, 24.0), Que::Quitar(vec![v.serie]), v.serie);
                    } else {
                        self.z.texto(fila, Align::Max, &hace(v.ts, self.ya), l_hace);
                    }
                }
                y += 26.0;
            }
            y -= 2.0;
        }
        if grande && cuantas > if abierta { 1 } else { 3 } {
            y += 6.0;
            if self.pinta {
                let s = if abierta { "Ver menos".to_owned() } else { format!("Ver los {cuantas}") };
                let r = caja(x, y, self.z.mide(&s, l_hace).ceil() + 2.0, 18.0);
                let color = if self.sobre(r) { t.texto } else { t.tenue };
                self.z.texto(
                    r.expand2(vec2(4.0, 0.0)).translate(vec2(4.0, 0.0)),
                    Align::Min,
                    &s,
                    letra(11.0, color).de(Peso::Medio),
                );
                self.zona(r, Que::Abrir(k.clone()));
            }
            y += 18.0;
        }

        // Lo que se puede hacer con ella.
        let mut pide = if grande { y - en.y + 12.0 } else { 64.0 };
        let claude = marca.is_some_and(App::es_claude);
        let suya = ventana(self.con.escritorio, n);
        let app = if suya.is_none() && !claude { (self.con.instalada)(&n.cruda.app) } else { None };
        // A dónde lleva: también lo usa la tarjeta entera.
        let va = match (&suya, &app) {
            (Some(v), _) => Some(format!("{k}\u{0}0x{:x}", v.direccion)),
            (None, Some((id, _))) => Some(format!("{k}\u{0}{id}")),
            _ => None,
        };
        if grande && (va.is_some() || !claude) {
            let (mut bx, by) = (en.x + 12.0, y + 12.0);
            pide += 28.0 + 12.0;
            if self.pinta {
                if let Some(va) = &va {
                    let s = match (&app, n.es_chat()) {
                        _ if claude => "Ir a la terminal".to_owned(),
                        (Some((_, nombre)), _) => format!("Abrir {}", marca.map_or(nombre.as_str(), |a| a.nombre)),
                        (_, true) => "Abrir el chat".into(),
                        _ => "Ir a la ventana".into(),
                    };
                    bx += self.boton((k, 0), pos2(bx, by), '\u{f03cc}', &s, true, Que::Ir(va.clone())) + 7.0;
                }
                if !claude {
                    let v = g.series();
                    bx += self.boton((k, 1), pos2(bx, by), '\u{f0954}', "Más tarde", false, Que::Tarde(v)) + 7.0;
                    let muda = (self.con.muda)(n.clave());
                    let (glifo, s) = if muda { ('\u{f009a}', "Activar avisos") } else { ('\u{f009b}', "Silenciar") };
                    let que = Que::Callar(n.clave().into(), n.nombre().into(), !muda);
                    self.boton((k, 2), pos2(bx, by), glifo, s, false, que);
                }
            }
        } else if let Some(va) = va.filter(|_| self.pinta) {
            // Sin botón, pero la tarjeta lleva igual: se apunta donde no se puede pulsar.
            self.zonas.insert(0, (Rect::NOTHING, Que::Ir(va)));
        }

        // Cuántas son y la cruz, encima de todo.
        if self.pinta {
            let cruz = caja(r.right() - 7.0 - 24.0, en.y + 10.0, 24.0, 24.0);
            self.cruz(cruz, Que::Quitar(g.series()), g.items[0].serie);
            if hay_etiqueta {
                let e = caja(cruz.left() - mide_etiqueta, en.y + 12.0, mide_etiqueta, 20.0);
                let sobre = self.sobre(e);
                let c = self.anim.si((k, "etiqueta"), sobre, 0.1);
                self.z.rect(e, 10.0, entre(t.encima(), t.apretado(), c));
                self.z.texto(caja(e.left() + 6.0, e.top(), 40.0, 20.0), Align::Min, &numero, l_numero);
                let gira = self.anim.si((k, "gira"), abierta, MEDIO) * std::f32::consts::PI;
                let centro = pos2(e.right() - 11.0, e.center().y);
                self.z.icono_girado(centro, '\u{f0140}', 12.0, t.medio(), gira, centro);
                self.zona(e, Que::Abrir(k.clone()));
            }
            (self.z, self.recorte) = antes;
        }
        pide
    }

    fn cruz(&mut self, r: Rect, que: Que, serie: u64) {
        let t = self.t;
        let sobre = self.sobre(r);
        let c = self.anim.si((serie, "cruz"), sobre, 0.1);
        self.z.circulo(r.center(), 9.0, con_alfa(t.texto, c * if t.claro { 0.2 } else { 0.3 }));
        self.z.icono(r, '\u{f0156}', 12.0, entre(t.tenue, t.texto, c));
        self.zona(r, que);
    }

    fn boton(&mut self, quien: (&str, usize), en: Pos2, glifo: char, s: &str, principal: bool, que: Que) -> f32 {
        let t = self.t;
        let l = letra(11.0, if principal { t.en_acento } else { t.texto }).fuerte();
        let g = self.z.tinta(glifo, 13.0);
        let ancho = 20.0 + g + 6.0 + self.z.mide(s, l).ceil();
        let r = caja(en.x, en.y, ancho, 28.0);
        let sobre = self.sobre(r);
        let c = self.anim.si((quien, "boton"), sobre, 0.1);
        let (de, a) = if principal { (t.acento, t.acento_encima()) } else { (t.encima(), t.apretado()) };
        self.z.rect(r, 8.0, entre(de, a, c));
        self.z.icono(caja(r.left() + 10.0, r.top(), g, 28.0), glifo, 13.0, l.color);
        self.z.texto(caja(r.left() + 16.0 + g, r.top(), ancho, 28.0), Align::Min, s, l);
        self.zona(r, que);
        ancho
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::nota::pruebas::nota;
    use crate::reloj::ms;
    use serde_json::json;

    fn con(v: &[(&str, &str, &str, f64)]) -> Campana {
        let mut c = Campana::default();
        for (app, titulo, cuerpo, dias) in v.iter().rev() {
            c.llega(&nota(json!({"app": app, "title": titulo, "body": cuerpo})), false, 0.0);
            c.guardadas[0].ts = ms() - dias * 86_400_000.0;
        }
        c
    }

    #[test]
    fn junta_por_dia_y_por_conversacion() {
        let c = con(&[
            ("discord", "Ana", "hola", 0.0),
            ("discord", "Luis", "ey", 0.0),
            ("discord", "Ana", "¿vienes?", 0.0),
            ("Copias", "Hecha", "", 3.0),
            ("discord", "Ana", "de antes", 3.0),
            ("Copias", "Hecha", "", 20.0),
        ]);
        let (g, f) = agrupar(&c, "", "");
        let ver: Vec<_> = g.iter().map(|g| (g.dia, g.nota().titulo.as_str(), g.items.len())).collect();
        let bien =
            [("Hoy", "Ana", 2), ("", "Luis", 1), ("Esta semana", "Hecha", 1), ("", "Ana", 1), ("Antes", "Hecha", 1)];
        assert_eq!(ver, bien);
        assert_eq!(
            f.iter().map(|f| (f.nombre.as_str(), f.cuantas)).collect::<Vec<_>>(),
            [("Discord", 4), ("Copias", 2)]
        );
        let (g, f) = agrupar(&c, "", "Copias");
        assert_eq!((g.len(), f.len()), (2, 2));
    }

    #[test]
    fn busca_sin_mirar_tildes() {
        let c = con(&[("discord", "Ana", "Canción **nueva**", 0.0), ("x", "Otra", "cosa", 0.0)]);
        assert_eq!(agrupar(&c, " cancion nueva", "").0.len(), 1);
        assert_eq!(agrupar(&c, "OTRA cosa x", "").0.len(), 1);
        assert!(agrupar(&c, "nada", "").0.is_empty());
    }

    #[test]
    fn dice_hace_cuanto() {
        let m = 60_000.0;
        let v = [0.0, 1.0, 59.0, 60.0, 1439.0, 1440.0].map(|n| hace(0.0, n * m));
        assert_eq!(v, ["ahora", "hace 1 min", "hace 59 min", "hace 1 h", "hace 23 h", "hace 1 d"]);
    }

    #[test]
    fn se_pinta_y_se_maneja() {
        let ctx = egui::Context::default();
        crate::zona::letras(&ctx);
        let (manda, _r) = calloop::channel::channel();
        let caras = Fotos::nuevas(crate::fotos::Clase::Caras, manda);
        let mut c = con(&[
            ("discord", "Ana", "hola", 0.0),
            ("discord", "Ana", "uno", 0.0),
            ("Copias", "Hecha", "<b>x</b>", 0.0),
            ("kitty", "Claude Code · irishell", "Listo", 9.0),
        ]);
        let mut l = Lista::default();
        let tema = crate::tema::Tema::nuevo();
        let mut ahora = 10.0;
        let mut pinta = |l: &mut Lista, c: &mut Campana, e: Entrada| {
            ahora += 1.0;
            let todo = caja(0.0, 0.0, 440.0, 860.0);
            let cruda = egui::RawInput { screen_rect: Some(todo), ..Default::default() };
            let mut o = ctx.run_ui(cruda, |ui| {
                let z = Zona { todo, p: ui.ctx().debug_painter(), tf: Default::default() };
                let e = Entrada { raton: e.raton, clics: e.clics.clone(), rueda: e.rueda, ..Default::default() };
                let con = Con {
                    caras: &caras,
                    escritorio: &Escritorio::default(),
                    instalada: &|a| (a == "discord").then(|| ("discord".into(), "Discord".into())),
                    muda: &|_| false,
                };
                l.pintar(&z, &tema.ahora(ahora), &e, (c, &con), ahora);
            });
            o.textures_delta.clear();
        };
        let nada = Entrada::default;
        pinta(&mut l, &mut c, nada());
        let donde = |l: &Lista, que: &dyn Fn(&Que) -> bool| {
            l.zonas.iter().rev().find(|z| que(&z.1) && z.0.is_positive()).map(|z| z.0.center())
        };
        let clic = |p: Option<Pos2>| Entrada { raton: p, clics: vec![p.unwrap()], ..Default::default() };
        // El botón de una app sin ventana la abre; la tarjeta, no.
        let p = donde(&l, &|q| matches!(q, Que::Ir(_)));
        pinta(&mut l, &mut c, clic(p));
        assert_eq!(l.haz(), [Haz::Abrir("discord".into()), Haz::Cerrar]);
        let e = clic(donde(&l, &|q| matches!(q, Que::Solo(k) if k == "Copias")));
        pinta(&mut l, &mut c, e);
        assert_eq!(l.solo, "Copias");
        let e = clic(donde(&l, &|q| *q == Que::Limpiar));
        pinta(&mut l, &mut c, e);
        assert_eq!(c.guardadas.len(), 3);
        pinta(&mut l, &mut c, nada());
        assert!(l.solo.is_empty()); // no quedaba ninguna
        let e = clic(donde(&l, &|q| *q == Que::Deshacer));
        pinta(&mut l, &mut c, e);
        assert_eq!(c.guardadas.len(), 4);
        pinta(&mut l, &mut c, nada()); // que lleguen a su sitio
        let alto = l.sitio.unwrap().height();
        let e = clic(donde(&l, &|q| matches!(q, Que::Abrir(_))));
        pinta(&mut l, &mut c, e);
        pinta(&mut l, &mut c, nada());
        assert!(l.abiertas.len() == 1 && l.sitio.unwrap().height() > alto);
        let e = clic(donde(&l, &|q| *q == Que::NoMolestar));
        pinta(&mut l, &mut c, e);
        assert_eq!(l.haz(), [Haz::NoMolestar]);
    }
}
