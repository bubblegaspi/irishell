//! La bandeja del sistema: los programas que hay en ella y su panel, con el menú de cada uno dentro.

use crate::animar::{Animar, Curva, MEDIO};
use crate::bus::{Icono, Opcion};
use crate::color::con_alfa;
use crate::entrada::{Entrada, Tecla};
use crate::fotos::Fotos;
use crate::tema::Tinta;
use crate::zona::{Zona, caja, cubrir, letra};
use egui::{Align, Pos2, Rect};
use std::collections::HashSet;

pub const ANCHO: f32 = 260.0;
const DENTRO: f32 = 12.0;
const REDONDO: f32 = 10.0;
const FILA: f32 = 32.0;
const LINEA: f32 = 28.0;
const RAYA: f32 = 9.0;
const ENTRE: f32 = 2.0;
/// Lo que corre con cada paso de la rueda, si no cabe entera.
const PASO: f32 = 90.0;

/// Lo que hay que hacer fuera.
#[derive(Clone, PartialEq, Debug)]
pub enum Haz {
    /// Quién, y si es con el botón de en medio.
    Activar(String, bool),
    /// Quién, dónde está su menú y qué submenú se va a ver.
    Menu(String, String, i32),
    Elegir(String, String, i32),
    Cerrar,
}

#[derive(Clone)]
enum Que {
    Programa(usize),
    /// «Abrir», la primera de su menú.
    Abrir,
    Opcion(i32, bool),
}

#[derive(Default)]
pub struct Bandeja {
    iconos: Vec<Icono>,
    orden: Vec<String>,
    /// De quién se ve el menú, lo que tiene, y qué submenús están abiertos.
    abierto: Option<String>,
    menu: Vec<Opcion>,
    dentro: HashSet<i32>,
    anim: Animar,
    baja: f32,
    zonas: Vec<(Rect, Que)>,
    pub sitio: Option<Rect>,
    haz: Vec<Haz>,
}

pub struct Pintada {
    pub espera: Option<f64>,
    pub encima: bool,
}

impl Bandeja {
    pub fn hay(&self) -> bool {
        !self.iconos.is_empty()
    }

    pub fn fotos(&self) -> impl Iterator<Item = &str> {
        self.iconos.iter().filter_map(|i| i.dibujo.as_deref())
    }

    pub fn haz(&mut self) -> Vec<Haz> {
        std::mem::take(&mut self.haz)
    }

    // ---- lo que cuenta el bus

    /// Uno nuevo, o uno que ha cambiado. Devuelve a quién hay que volver a mirar.
    pub fn llega(&mut self, i: Icono) -> Option<String> {
        if i.hay_que_mirarlo() {
            return self.iconos.iter().find(|x| x.es(&i.quien)).map(|x| x.quien.clone());
        }
        match self.iconos.iter_mut().find(|x| x.quien == i.quien) {
            Some(x) => *x = i,
            None => self.iconos.push(i),
        }
        self.ordenar();
        None
    }

    pub fn lista(&mut self, v: Vec<String>) {
        self.orden = v;
        self.ordenar();
    }

    /// Los que no estaban en la lista han llegado después.
    fn ordenar(&mut self) {
        let orden = &self.orden;
        self.iconos.sort_by_key(|i| orden.iter().position(|o| *o == i.quien).unwrap_or(usize::MAX));
    }

    pub fn se_va(&mut self, quien: &str) {
        self.iconos.retain(|i| i.quien != quien);
        if self.abierto.as_deref() == Some(quien) {
            self.plegar();
        }
    }

    pub fn vaciar(&mut self) {
        self.iconos.clear();
        self.plegar();
    }

    pub fn menu(&mut self, quien: &str, v: Vec<Opcion>) {
        if self.abierto.as_deref() == Some(quien) {
            self.menu = v;
        }
    }

    pub fn menu_viejo(&mut self, cual: &str) {
        let suyo = self.iconos.iter().find(|i| self.abierto.as_ref() == Some(&i.quien) && i.es_su_menu(cual));
        if let Some(i) = suyo {
            self.haz.push(Haz::Menu(i.quien.clone(), i.menu.clone().unwrap_or_default(), 0));
        }
    }

    // ---- el panel

    pub fn empezar(&mut self) {
        self.plegar();
        self.anim = Animar::default();
        (self.sitio, self.baja) = (None, 0.0);
        self.zonas.clear();
    }

    fn plegar(&mut self) {
        self.abierto = None;
        self.menu.clear();
        self.dentro.clear();
    }

    fn raton(&mut self, e: &Entrada) {
        let en = |p: &Pos2| self.zonas.iter().find(|z| z.0.contains(*p)).map(|z| z.1.clone());
        let medios: Vec<Que> = e.medios.iter().filter_map(en).collect();
        let clics: Vec<Que> = e.clics.iter().filter_map(en).collect();
        for q in medios {
            if let Que::Programa(i) = q
                && let Some(i) = self.iconos.get(i)
            {
                self.haz.extend([Haz::Activar(i.quien.clone(), true), Haz::Cerrar]);
            }
        }
        for q in clics {
            let abierto = self.iconos.iter().find(|i| self.abierto.as_ref() == Some(&i.quien));
            match q {
                Que::Programa(i) => {
                    let Some(i) = self.iconos.get(i).cloned() else { continue };
                    let era = self.abierto.as_ref() == Some(&i.quien);
                    match i.menu {
                        Some(m) => {
                            self.plegar();
                            if !era {
                                self.haz.push(Haz::Menu(i.quien.clone(), m, 0));
                                self.abierto = Some(i.quien);
                            }
                        }
                        None => self.haz.extend([Haz::Activar(i.quien, false), Haz::Cerrar]),
                    }
                }
                Que::Abrir => {
                    if let Some(i) = abierto {
                        self.haz.extend([Haz::Activar(i.quien.clone(), false), Haz::Cerrar]);
                    }
                }
                Que::Opcion(id, abre) => {
                    let Some(i) = abierto else { continue };
                    let (quien, menu) = (i.quien.clone(), i.menu.clone().unwrap_or_default());
                    if !abre {
                        self.haz.extend([Haz::Elegir(quien, menu, id), Haz::Cerrar]);
                    } else if !self.dentro.remove(&id) {
                        self.dentro.insert(id);
                        self.haz.push(Haz::Menu(quien, menu, id));
                    }
                }
            }
        }
    }

    pub fn pintar(&mut self, z: &Zona, t: &Tinta, e: &Entrada, fotos: &Fotos, ahora: f64) -> Pintada {
        self.anim.empezar(ahora);
        if e.teclas.iter().any(|t| t.cual == Tecla::Escape) {
            self.haz.push(Haz::Cerrar);
        }
        self.raton(e);
        self.zonas.clear();

        // Lo que va en cada línea, y lo que ocupa.
        let mut filas: Vec<(Linea, f32, f32)> = Vec::new();
        for (i, p) in self.iconos.iter().enumerate() {
            filas.push((Linea::Programa(i, p), 0.0, FILA));
            if self.abierto.as_ref() == Some(&p.quien) {
                if !p.solo_menu {
                    filas.push((Linea::Abrir, 12.0, LINEA));
                }
                aplanar(&self.menu, &self.dentro, 12.0, &mut filas);
            }
        }
        let entera = filas.iter().map(|f| f.2 + ENTRE).sum::<f32>() - ENTRE;
        let cabe = (z.todo.height() - 2.0 * DENTRO).min(entera).max(0.0);
        let alto = cabe + 2.0 * DENTRO;
        let r = caja(0.0, 0.0, ANCHO, self.anim.hacia("alto", alto, MEDIO, Curva::Salir));
        self.sitio = Some(caja(r.left(), 0.0, ANCHO, alto));
        z.superficie(r, REDONDO, t.colgante(), t.linea());
        self.baja = (self.baja - e.rueda * PASO).clamp(0.0, entera.max(cabe) - cabe);
        let baja = self.anim.hacia("baja", self.baja, 0.22, Curva::Salir);
        let hueco = caja(r.left() + DENTRO, DENTRO, ANCHO - 2.0 * DENTRO, (r.height() - 2.0 * DENTRO).max(0.0));
        let z = z.recortada(hueco);

        let mut y = DENTRO - baja;
        let mut encima = false;
        for (l, sangra, alto) in filas {
            let f = caja(hueco.left() + sangra, y, hueco.width() - sangra, alto);
            y += alto + ENTRE;
            let visible = f.intersect(hueco);
            if !visible.is_positive() {
                continue;
            }
            let sobre = e.raton.is_some_and(|p| visible.contains(p));
            let mut fondo = |quien: (&str, i64), si: bool| {
                let c = self.anim.si(quien, si, 0.1);
                z.rect(f, 6.0, con_alfa(t.sutil(), t.sutil().a() as f32 / 255.0 * c));
            };
            let flecha = |arriba: bool, x: f32| {
                let g = if arriba { '\u{f0143}' } else { '\u{f0140}' };
                z.icono(caja(x - 14.0, f.top(), 14.0, alto), g, 13.0, t.tenue);
            };
            match l {
                Linea::Programa(i, p) => {
                    let suyo = self.abierto.as_ref() == Some(&p.quien);
                    fondo((&p.quien, 0), sobre || suyo);
                    if let Some(foto) = p.dibujo.as_deref().and_then(|d| fotos.ver(d)) {
                        let r = caja(f.left() + 8.0, f.top() + 8.0, 16.0, 16.0);
                        z.imagen(r, 0.0, foto.nitida.id(), cubrir(foto.nitida.aspect_ratio(), 1.0), 1.0);
                    }
                    let texto = caja(f.left() + 32.0, f.top(), f.width() - 62.0, alto);
                    z.texto(texto, Align::Min, &p.nombre, letra(13.0, t.texto));
                    if p.menu.is_some() {
                        flecha(suyo, f.right() - 8.0);
                    }
                    self.zonas.push((visible, Que::Programa(i)));
                    encima |= sobre;
                }
                Linea::Abrir => {
                    fondo(("", -1), sobre);
                    let texto = caja(f.left() + 26.0, f.top(), f.width() - 34.0, alto);
                    z.texto(texto, Align::Min, "Abrir", letra(12.0, t.texto));
                    self.zonas.push((visible, Que::Abrir));
                    encima |= sobre;
                }
                Linea::Opcion(o) if o.raya => {
                    z.rect(caja(f.left(), f.top() + 4.0, f.width(), 1.0), 0.0, t.linea());
                }
                Linea::Opcion(o) => {
                    fondo(("opcion", o.id as i64), sobre && o.activa);
                    let color = if o.activa { t.texto } else { t.tenue };
                    if o.puesta {
                        let g = if o.redonda { '\u{f0765}' } else { '\u{f012c}' };
                        z.icono(caja(f.left() + 6.0, f.top(), 16.0, alto), g, 13.0, color);
                    }
                    let ancho = f.width() - 26.0 - if o.abre { 26.0 } else { 8.0 };
                    let texto = caja(f.left() + 26.0, f.top(), ancho, alto);
                    z.texto(texto, Align::Min, &o.texto, letra(12.0, color));
                    if o.abre {
                        flecha(self.dentro.contains(&o.id), f.right() - 6.0);
                    }
                    if o.activa {
                        self.zonas.push((visible, Que::Opcion(o.id, o.abre)));
                        encima |= sobre;
                    }
                }
            }
        }
        // Lo que se ha pulsado se ve ya, sin esperar a que se mueva el ratón.
        let espera = (self.anim.sigue || !e.clics.is_empty()).then_some(ahora);
        Pintada { espera, encima }
    }

    pub fn estado(&self) -> serde_json::Value {
        serde_json::json!({
            "items": self.iconos.iter().map(|i| &i.nombre).collect::<Vec<_>>(),
            "menu": self.abierto.is_some().then(|| self.menu.iter().map(|o| &o.texto).collect::<Vec<_>>())
        })
    }
}

enum Linea<'a> {
    Programa(usize, &'a Icono),
    Abrir,
    Opcion(&'a Opcion),
}

/// Los submenús abiertos van debajo de su línea, un poco más adentro.
fn aplanar<'a>(v: &'a [Opcion], dentro: &HashSet<i32>, sangra: f32, filas: &mut Vec<(Linea<'a>, f32, f32)>) {
    for o in v {
        filas.push((Linea::Opcion(o), sangra, if o.raya { RAYA } else { LINEA }));
        if o.abre && dentro.contains(&o.id) && sangra < 100.0 {
            aplanar(&o.hijas, dentro, sangra + 12.0, filas);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn abre_menus_y_submenus() {
        let ctx = egui::Context::default();
        crate::zona::letras(&ctx);
        let (manda, _r) = calloop::channel::channel();
        let fotos = Fotos::nuevas(crate::fotos::Clase::Barra, manda);
        let tema = crate::tema::Tema::nuevo();
        let mut b = Bandeja::default();
        assert!(b.llega(Icono::de_prueba(":1.7/a", "Uno", Some("/m"))).is_none());
        b.llega(Icono::de_prueba(":1.8/b", "Dos", None));
        // Un aviso de que ha cambiado no es otro programa.
        assert_eq!(b.llega(Icono::cambiado(":1.7", "/a")).as_deref(), Some(":1.7/a"));
        let mut ahora = 1.0;
        let mut pinta = |b: &mut Bandeja, clic: Option<Pos2>| {
            ahora += 1.0;
            let todo = caja(0.0, 0.0, 264.0, 600.0);
            let cruda = egui::RawInput { screen_rect: Some(todo), ..Default::default() };
            let e = Entrada { raton: clic, clics: clic.into_iter().collect(), ..Default::default() };
            let mut o = ctx.run_ui(cruda, |ui| {
                let z = Zona { todo, p: ui.ctx().debug_painter(), tf: Default::default() };
                b.pintar(&z, &tema.ahora(ahora), &e, &fotos, ahora);
            });
            o.textures_delta.clear();
            b.haz()
        };
        let en = |b: &Bandeja, i: usize| Some(b.zonas[i].0.center());
        pinta(&mut b, None);
        let alto = b.sitio.unwrap().height();
        assert_eq!(alto, 24.0 + 66.0);
        let p = en(&b, 0);
        assert_eq!(pinta(&mut b, p), [Haz::Menu(":1.7/a".into(), "/m".into(), 0)]);
        let o = |id, texto: &str, abre| Opcion { id, texto: texto.into(), activa: true, abre, ..Default::default() };
        let hijas = vec![o(4, "Dentro", false)];
        b.menu(
            ":1.7/a",
            vec![o(1, "x", false), Opcion { raya: true, ..o(2, "", false) }, Opcion { hijas, ..o(3, "Más", true) }],
        );
        b.menu(":1.9/z", vec![]); // el de otro no cambia nada
        pinta(&mut b, None);
        pinta(&mut b, None);
        assert_eq!(b.sitio.unwrap().height(), alto + 3.0 * 30.0 + 11.0);
        // Programa, «Abrir», x, Más, el otro programa.
        assert_eq!(b.zonas.len(), 5);
        let p = en(&b, 3);
        assert_eq!(pinta(&mut b, p), [Haz::Menu(":1.7/a".into(), "/m".into(), 3)]);
        pinta(&mut b, None);
        assert_eq!(b.zonas.len(), 6);
        let p = en(&b, 4);
        assert_eq!(pinta(&mut b, p), [Haz::Elegir(":1.7/a".into(), "/m".into(), 4), Haz::Cerrar]);
        let p = en(&b, 5);
        assert_eq!(pinta(&mut b, p), [Haz::Activar(":1.8/b".into(), false), Haz::Cerrar]);
        b.se_va(":1.7/a");
        assert!(b.abierto.is_none() && b.hay());
    }
}
